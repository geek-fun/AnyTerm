use portable_pty::CommandBuilder;
use std::path::PathBuf;
use tauri::async_runtime::spawn_blocking;

const DISCOVERY_FAILED: &str = "LOCAL_SHELL_DISCOVERY_FAILED";

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Shell {
    id: String,
    name: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    wsl: bool,
}

enum Launch {
    #[cfg(unix)]
    Default,
    Program {
        program: PathBuf,
        args: Vec<String>,
    },
}

struct Profile {
    shell: Shell,
    launch: Launch,
}

impl Profile {
    #[cfg(unix)]
    fn default_shell() -> Self {
        Self {
            shell: Shell {
                id: "default".into(),
                name: String::new(),
                wsl: false,
            },
            launch: Launch::Default,
        }
    }

    fn new(id: &str, name: &str, program: PathBuf, args: &[&str]) -> Self {
        Self {
            shell: Shell {
                id: id.into(),
                name: name.into(),
                wsl: false,
            },
            launch: Launch::Program {
                program,
                args: args.iter().map(|arg| (*arg).into()).collect(),
            },
        }
    }

    fn command(self) -> CommandBuilder {
        let mut command = match self.launch {
            #[cfg(unix)]
            Launch::Default => {
                // portable-pty runs the user's shell with argv[0] = "-<name>" so shells that do
                // not accept "-l" still start as login shells.
                let mut command = CommandBuilder::new_default_prog();
                let shell = command.get_shell();
                command.env("SHELL", shell);
                command
            }
            Launch::Program { program, args } => {
                let mut command = CommandBuilder::new(&program);
                command.args(&args);
                #[cfg(unix)]
                command.env("SHELL", &program);
                command
            }
        };
        if let Some(home) = dirs::home_dir() {
            command.cwd(home);
        }
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        #[cfg(target_os = "macos")]
        set_locale_fallback(&mut command);
        command
    }
}

#[cfg(target_os = "macos")]
fn set_locale_fallback(command: &mut CommandBuilder) {
    // Finder and Spotlight can start the app without a locale in its environment.
    if ["LANG", "LC_ALL", "LC_CTYPE"]
        .into_iter()
        .all(|key| command.get_env(key).is_none_or(std::ffi::OsStr::is_empty))
    {
        command.env("LC_CTYPE", "UTF-8");
    }
}

fn path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .iter()
        .flat_map(std::env::split_paths)
        .filter(|path| path.is_absolute())
        .collect()
}

#[cfg(any(windows, test))]
fn merge_shells(
    native: Vec<Profile>,
    wsl: Result<Vec<Profile>, String>,
) -> Result<Vec<Shell>, String> {
    let wsl = match wsl {
        Ok(profiles) => profiles,
        Err(error) if native.is_empty() => return Err(error),
        Err(error) => {
            log::warn!("Skipping WSL shell discovery: {error}");
            Vec::new()
        }
    };
    Ok(native
        .into_iter()
        .chain(wsl)
        .map(|profile| profile.shell)
        .collect())
}

pub(super) async fn list() -> Result<Vec<Shell>, String> {
    let native = spawn_blocking(platform::profiles)
        .await
        .map_err(|_| DISCOVERY_FAILED)?;
    #[cfg(windows)]
    return merge_shells(native, platform::wsl().await);
    #[cfg(not(windows))]
    Ok(native.into_iter().map(|profile| profile.shell).collect())
}

pub(super) async fn command(id: &str) -> Result<CommandBuilder, String> {
    #[cfg(windows)]
    let wsl = if id.starts_with("wsl:") {
        Some(platform::wsl().await?)
    } else {
        None
    };
    let id = id.to_owned();
    spawn_blocking(move || {
        #[cfg(windows)]
        if let Some(profiles) = wsl {
            return select(profiles, &id);
        }
        select(platform::profiles(), &id)
    })
    .await
    .map_err(|_| "LOCAL_TERMINAL_OPEN_FAILED")?
}

fn select(profiles: Vec<Profile>, id: &str) -> Result<CommandBuilder, String> {
    profiles
        .into_iter()
        .find(|profile| profile.shell.id == id)
        .map(Profile::command)
        .ok_or_else(|| "LOCAL_SHELL_NOT_FOUND".into())
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    pub(super) fn executable(path: &Path) -> bool {
        if !path.is_absolute() || !path.metadata().is_ok_and(|metadata| metadata.is_file()) {
            return false;
        }
        CString::new(path.as_os_str().as_bytes())
            .is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::X_OK) == 0 })
    }

    pub(super) fn profiles() -> Vec<Profile> {
        let mut profiles = vec![Profile::default_shell()];
        let configured = std::fs::read_to_string("/etc/shells").unwrap_or_default();
        let mut dirs = path_dirs();
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from));
        for name in ["zsh", "bash", "fish"] {
            let paths = dirs.iter().map(|dir| dir.join(name)).chain(
                configured
                    .lines()
                    .map(str::trim)
                    .map(PathBuf::from)
                    .filter(|path| path.file_name().is_some_and(|file| file == name)),
            );
            if let Some(path) = paths.into_iter().find(|path| executable(path)) {
                profiles.push(Profile::new(name, name, path, &["-l"]));
            }
        }
        profiles
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::time::Duration;
    use tokio::process::Command;
    use winreg::{enums::*, RegKey};

    fn system_program(name: &str) -> Option<PathBuf> {
        let path = PathBuf::from(std::env::var_os("SystemRoot")?)
            .join("System32")
            .join(name);
        (path.is_absolute() && path.is_file()).then_some(path)
    }

    fn program_dirs() -> impl Iterator<Item = PathBuf> {
        ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    }

    fn git_bash() -> Option<PathBuf> {
        let installed = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
            .into_iter()
            .flat_map(|root| {
                [KEY_WOW64_64KEY, KEY_WOW64_32KEY]
                    .into_iter()
                    .filter_map(move |view| {
                        RegKey::predef(root)
                            .open_subkey_with_flags(r"SOFTWARE\GitForWindows", KEY_READ | view)
                            .ok()?
                            .get_value::<String, _>("InstallPath")
                            .ok()
                            .map(PathBuf::from)
                    })
            });
        installed
            .chain(program_dirs().map(|dir| dir.join("Git")))
            .chain(
                std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("Programs/Git")),
            )
            .chain(path_dirs().into_iter().filter_map(|dir| {
                dir.join("git.exe")
                    .is_file()
                    .then(|| dir.parent().map(PathBuf::from))
                    .flatten()
            }))
            .filter(|path| path.is_absolute())
            .map(|root| root.join("bin/bash.exe"))
            .find(|path| path.is_file())
    }

    pub(super) fn profiles() -> Vec<Profile> {
        let mut profiles = Vec::new();
        let cmd = system_program("cmd.exe");
        let default = std::env::var_os("COMSPEC")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_file())
            .or_else(|| cmd.clone());
        if let Some(path) = default {
            profiles.push(Profile::new("default", "", path, &[]));
        }
        let pwsh = path_dirs()
            .into_iter()
            .map(|dir| dir.join("pwsh.exe"))
            .chain(program_dirs().map(|dir| dir.join("PowerShell/7/pwsh.exe")))
            .find(|path| path.is_file());
        if let Some(path) = pwsh {
            profiles.push(Profile::new("pwsh", "PowerShell", path, &[]));
        }
        if let Some(path) = system_program("WindowsPowerShell/v1.0/powershell.exe") {
            profiles.push(Profile::new("powershell", "Windows PowerShell", path, &[]));
        }
        if let Some(path) = cmd {
            profiles.push(Profile::new("cmd", "Command Prompt (CMD)", path, &[]));
        }
        if let Some(path) = git_bash() {
            profiles.push(Profile::new(
                "git-bash",
                "Git Bash",
                path,
                &["--login", "-i"],
            ));
        }
        profiles
    }

    pub(super) async fn wsl() -> Result<Vec<Profile>, String> {
        let Some(path) = spawn_blocking(|| system_program("wsl.exe"))
            .await
            .map_err(|_| DISCOVERY_FAILED)?
        else {
            return Ok(Vec::new());
        };
        let output = tokio::time::timeout(
            Duration::from_secs(5),
            Command::new(&path)
                .args(["--list", "--quiet"])
                .kill_on_drop(true)
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .output(),
        )
        .await
        .map_err(|_| DISCOVERY_FAILED)?
        .map_err(|_| DISCOVERY_FAILED)?;
        // WSL returns a failing status when it or its distributions have not been installed.
        if !output.status.success() {
            return Ok(Vec::new());
        }
        Ok(wsl_names(&output.stdout)
            .into_iter()
            .map(|name| {
                let mut profile = Profile::new(
                    &format!("wsl:{name}"),
                    &name,
                    path.clone(),
                    &["--distribution", &name, "--cd", "~"],
                );
                profile.shell.wsl = true;
                profile
            })
            .collect())
    }
}

#[cfg(any(windows, test))]
fn wsl_names(bytes: &[u8]) -> Vec<String> {
    let text = if bytes.starts_with(&[0xff, 0xfe]) || bytes.contains(&0) {
        String::from_utf16_lossy(
            &bytes
                .chunks_exact(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter(|name| !name.trim().is_empty() && !name.chars().any(char::is_control))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_shell_uses_utf8_when_locale_is_missing() {
        use std::ffi::OsStr;

        let mut command = CommandBuilder::new("/bin/zsh");
        command.env_clear();
        set_locale_fallback(&mut command);
        assert_eq!(command.get_env("LC_CTYPE"), Some(OsStr::new("UTF-8")));

        for key in ["LANG", "LC_ALL", "LC_CTYPE"] {
            command.env_clear();
            command.env(key, "C");
            set_locale_fallback(&mut command);
            assert_eq!(command.get_env(key), Some(OsStr::new("C")));
            if key != "LC_CTYPE" {
                assert_eq!(command.get_env("LC_CTYPE"), None);
            }
        }
    }

    #[test]
    fn decodes_wsl_names_without_splitting_on_spaces() {
        let list = "Ubuntu\r\nWork Debian\r\n开发\r\n";
        let encoded: Vec<_> = list.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let expected = ["Ubuntu", "Work Debian", "开发"];
        assert_eq!(wsl_names(&encoded), expected);
        assert_eq!(wsl_names(list.as_bytes()), expected);
    }

    #[test]
    fn only_accepts_discovered_profile_ids() {
        assert!(select(platform::profiles(), "default").is_ok());
        assert!(select(platform::profiles(), "unknown").is_err());
    }

    #[test]
    fn keeps_native_shells_when_wsl_discovery_fails() {
        let native = vec![Profile::new(
            "pwsh",
            "PowerShell",
            PathBuf::from("/pwsh"),
            &[],
        )];
        let shells = merge_shells(native, Err("LOCAL_SHELL_DISCOVERY_FAILED".into())).unwrap();
        assert_eq!(shells.len(), 1);
        assert_eq!(shells[0].id, "pwsh");
        assert!(merge_shells(Vec::new(), Err("LOCAL_SHELL_DISCOVERY_FAILED".into())).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn unix_default_shell_uses_portable_pty_default_prog() {
        let command = select(platform::profiles(), "default").unwrap();
        assert!(command.is_default_prog());
        assert!(command.get_env("SHELL").is_some());
    }

    #[cfg(unix)]
    #[test]
    fn unix_executable_checks_current_user_access() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("shell");
        std::fs::write(&file, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(!platform::executable(&file));
        assert!(!platform::executable(dir.path()));

        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(platform::executable(&file));
    }
}
