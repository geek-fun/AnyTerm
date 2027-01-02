use crate::{russh, ForwardingHandler, SshSessions};
use russh::client::Handle;
use russh::ChannelMsg;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tauri::State;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Multiplexer {
    id: u32,
    server: u32,
    created: u64,
    name: String,
    attached: u32,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Shell {
    Bash,
    Zsh,
    Fish,
    Pwsh,
}

// The remote name is display-only. Only numeric tmux identifiers are sent back.
const FORMAT: &str =
    "'AT:#{session_id}:#{pid}:#{session_created}:#{session_attached}:#{session_name}'";
const UNAVAILABLE: &str = "TMUX_UNAVAILABLE";
const MISSING: &str = "TMUX_SESSION_GONE";

fn parse(line: &str) -> Option<Multiplexer> {
    let mut fields = line.strip_prefix("AT:$")?.splitn(5, ':');
    Some(Multiplexer {
        id: fields.next()?.parse().ok()?,
        server: fields.next()?.parse().ok()?,
        created: fields.next()?.parse().ok()?,
        attached: fields.next()?.parse().ok()?,
        name: fields
            .next()?
            .chars()
            .filter(|c| !c.is_control())
            .take(128)
            .collect(),
    })
}

async fn discover(
    handle: &Handle<ForwardingHandler>,
    create: bool,
) -> Result<Vec<Multiplexer>, String> {
    let command = if create {
        format!(
            "tmux new-session -d -P -F {FORMAT} -s anyterm-{}",
            uuid::Uuid::new_v4().simple()
        )
    } else {
        format!("env LC_MESSAGES=C tmux list-sessions -F {FORMAT}")
    };
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut channel = handle
            .channel_open_session()
            .await
            .map_err(|_| UNAVAILABLE)?;
        channel.exec(true, command).await.map_err(|_| UNAVAILABLE)?;
        channel.eof().await.map_err(|_| UNAVAILABLE)?;
        let mut data = Vec::new();
        let mut errors = Vec::new();
        let mut status = None;
        while let Some(msg) = channel.wait().await {
            match msg {
                ChannelMsg::Data { data: bytes } => data.extend_from_slice(&bytes),
                ChannelMsg::ExtendedData { data: bytes, .. } => errors.extend_from_slice(&bytes),
                ChannelMsg::ExitStatus { exit_status } => status = Some(exit_status),
                ChannelMsg::Failure => return Err(UNAVAILABLE.to_owned()),
                ChannelMsg::Close => break,
                _ => {}
            }
            if data.len() + errors.len() > 64 * 1024 {
                return Err(UNAVAILABLE.to_owned());
            }
        }
        let error = String::from_utf8_lossy(&errors);
        if !create
            && status == Some(1)
            && (error.contains("no server running")
                || error.contains("no sessions")
                || error.contains("No such file or directory"))
        {
            return Ok(Vec::new());
        }
        let list: Vec<_> = String::from_utf8_lossy(&data)
            .lines()
            .filter_map(parse)
            .take(256)
            .collect();
        if status != Some(0) || list.is_empty() {
            return Err(UNAVAILABLE.to_owned());
        }
        Ok(list)
    })
    .await
    .map_err(|_| UNAVAILABLE.to_owned())?
}

#[tauri::command]
pub(crate) async fn ssh_tmux_sessions(
    sessions: State<'_, SshSessions>,
    session_id: String,
    create: bool,
) -> Result<Vec<Multiplexer>, String> {
    let handle = sessions
        .0
        .lock()
        .await
        .get(&session_id)
        .ok_or("SSH_SESSION_NOT_FOUND")?
        .handle
        .clone();
    discover(&handle, create).await
}

pub(crate) async fn attach(
    handle: &Handle<ForwardingHandler>,
    target: &Multiplexer,
) -> Result<String, String> {
    let matches = discover(handle, false)
        .await?
        .iter()
        .any(|s| s.id == target.id && s.server == target.server && s.created == target.created);
    if !matches {
        return Err(MISSING.into());
    }
    Ok(format!("exec tmux attach-session -t '${}'", target.id))
}

fn quote(value: &str) -> String {
    // Fish also interprets double backslashes inside single quotes. Quote
    // each backslash outside the string so all three login shells agree.
    let mut quoted = String::from("'");
    for ch in value.chars() {
        match ch {
            '\'' => quoted.push_str("'\\''"),
            '\\' => quoted.push_str("'\\\\'"),
            _ => quoted.push(ch),
        }
    }
    quoted.push('\'');
    quoted
}

// Ask the account's actual command interpreter for its version. A configured
// path alone can name a wrapper or an incompatible shell. Never interpolate
// server output into a launch command.
const DETECT: &str = r#"echo "AnyTerm|$SHELL|$BASH_VERSION|$ZSH_VERSION|$version|$PSHOME""#;

fn detected_shell(report: &str) -> Option<Shell> {
    let fields: Vec<_> = report.split('|').collect();
    let ["AnyTerm", path, bash, zsh, fish, ps_home] = fields.as_slice() else {
        return None;
    };
    if report.chars().any(char::is_control) {
        return None;
    }
    let version = |text: &str| {
        let mut parts = text.split('.');
        Some((
            parts.next()?.parse::<u16>().ok()?,
            parts.next()?.parse::<u16>().ok()?,
        ))
    };
    match path.rsplit('/').next()? {
        "bash" if version(bash)? >= (4, 4) => Some(Shell::Bash),
        "zsh" if version(zsh)? >= (5, 0) => Some(Shell::Zsh),
        "fish" if version(fish)? >= (3, 0) => Some(Shell::Fish),
        "" | "pwsh"
            if ps_home
                .replace('\\', "/")
                .to_ascii_lowercase()
                .ends_with("/powershell/7") =>
        {
            Some(Shell::Pwsh)
        }
        _ => None,
    }
}

pub(crate) async fn detect(handle: &Handle<ForwardingHandler>) -> Option<Shell> {
    let report = tokio::time::timeout(
        Duration::from_millis(1500),
        crate::host_system::query(handle, DETECT),
    )
    .await
    .ok()??;
    detected_shell(&report)
}

// No commands are typed into an existing PTY or appended to startup files.
pub(crate) fn launch(shell: Shell, nonce: uuid::Uuid, automatic: bool) -> String {
    let bind = |script: &str| {
        script.replace(
            "AnyTermIdentity=",
            &format!("AnyTermIdentity={};", nonce.simple()),
        )
    };
    match shell {
        Shell::Bash => {
            let init = r#"
[[ ! -r ~/.bashrc ]] || source ~/.bashrc
__anyterm_user=$(command id -un 2>/dev/null) || __anyterm_user=""
__anyterm_prompt() {
  local rc=$?
  local dir=$PWD
  [[ $dir != *[[:cntrl:]]* ]] || dir=''
  printf '\033]133;D;%s\007\033]633;P;AnyTermIdentity=%s;%s\007\033]633;P;Cwd=%s\007\033]133;A\007' "$rc" "$EUID" "$__anyterm_user" "${dir//\\/\\\\}"
  return "$rc"
}
if [[ $(declare -p PROMPT_COMMAND 2>/dev/null) == 'declare -a'* ]]; then
  PROMPT_COMMAND=(__anyterm_prompt "${PROMPT_COMMAND[@]}")
else
  PROMPT_COMMAND="__anyterm_prompt${PROMPT_COMMAND:+; $PROMPT_COMMAND}"
fi
PS1+='\[\e]133;B\a\]'
PS0=$'\e]133;C\a'"${PS0-}"
"#;
            // --rcfile and --login are mutually exclusive in Bash. Respect
            // login profile precedence and let the profile decide about .bashrc.
            let init = if automatic {
                init.replace(
                    "[[ ! -r ~/.bashrc ]] || source ~/.bashrc",
                    r#"
[[ ! -r /etc/profile ]] || source /etc/profile
for __anyterm_profile in ~/.bash_profile ~/.bash_login ~/.profile; do
  if [[ -r "$__anyterm_profile" ]]; then
    source "$__anyterm_profile"
    break
  fi
done
unset __anyterm_profile
"#,
                )
            } else {
                init.to_owned()
            };
            let script = format!("exec bash --rcfile <(printf %s {}) -i", quote(&bind(&init)));
            format!("exec bash -c {}", quote(&script))
        }
        Shell::Zsh => {
            // zsh has no --rcfile. Use a private, per-session ZDOTDIR with cleanup on exit.
            let script = r#"
set -eu
dir=$(mktemp -d "${TMPDIR:-/tmp}/anyterm.XXXXXXXX")
trap 'rm -f "$dir/.zshrc"; rmdir "$dir"' EXIT
trap 'exit 1' HUP INT TERM
cat >"$dir/.zshrc" <<'AT_ZSH'
ZDOTDIR=$AT_ORIGINAL_ZDOTDIR
unset AT_ORIGINAL_ZDOTDIR
[[ ! -r "$ZDOTDIR/.zshrc" ]] || source "$ZDOTDIR/.zshrc"
__anyterm_user=$(command id -un 2>/dev/null) || __anyterm_user=""
__anyterm_precmd() {
  local rc=$?
  local dir=$PWD
  [[ $dir != *[[:cntrl:]]* ]] || dir=''
  printf '\033]133;D;%s\007\033]633;P;AnyTermIdentity=%s;%s\007\033]633;P;Cwd=%s\007\033]133;A\007' "$rc" "$EUID" "$__anyterm_user" "${dir//\\/\\\\}"
  return "$rc"
}
__anyterm_preexec() { printf '\033]133;C\007'; }
typeset -ga precmd_functions preexec_functions
precmd_functions=(__anyterm_precmd "${precmd_functions[@]}")
preexec_functions=(__anyterm_preexec "${preexec_functions[@]}")
PROMPT+=$'%{\033]133;B\007%}'
AT_ZSH
export AT_ORIGINAL_ZDOTDIR="${ZDOTDIR:-$HOME}"
export ZDOTDIR="$dir"
zsh -i
"#;
            let script = if automatic {
                script.replace("zsh -i", r#"
printf '%s\n' '[[ ! -r "$AT_ORIGINAL_ZDOTDIR/.zprofile" ]] || source "$AT_ORIGINAL_ZDOTDIR/.zprofile"' >"$dir/.zprofile"
trap 'rm -f "$dir/.zprofile" "$dir/.zshrc"; rmdir "$dir"' EXIT
zsh -il"#)
            } else {
                script.to_owned()
            };
            format!("exec sh -c {}", quote(&bind(&script)))
        }
        Shell::Pwsh => {
            // Preserve the profile's prompt and PSReadLine bindings in this process.
            let init = r#"
$global:AnyTermPrompt = $function:prompt
if (Get-Command PSConsoleHostReadLine -CommandType Function -ErrorAction SilentlyContinue) {
  $global:AnyTermReadLine = $function:PSConsoleHostReadLine
  function global:PSConsoleHostReadLine {
    $line = & $global:AnyTermReadLine
    if ($null -ne $line) { [Console]::Write("`e]133;C`a") }
    return $line
  }
}
function global:prompt {
  $ok = $?
  $text = & $global:AnyTermPrompt
  $dir = $PWD.Path.Replace('\','\\')
  if ($dir -match '\p{Cc}') { $dir = '' }
  $user = [Environment]::UserName
  $rc = [int](!$ok)
  return ("`e]133;D;$rc`a`e]633;P;AnyTermIdentity=;$user`a`e]633;P;Cwd=$dir`a`e]133;A`a$text`e]133;B`a")
}
"#;
            let bytes: Vec<_> = bind(init)
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            format!(
                "pwsh -NoLogo -NoExit -EncodedCommand {}",
                data_encoding::BASE64.encode(&bytes)
            )
        }
        Shell::Fish => {
            let script = r#"
set -g __anyterm_user (command id -un)
set -g __anyterm_uid (command id -u)
function __anyterm_start --on-event fish_preexec
  printf '\033]133;C\007'
end
function __anyterm_end --on-event fish_postexec
  printf '\033]133;D;%s\007' $status
end
function __anyterm_prompt --on-event fish_prompt
  set -l dir "$PWD"
  string match -qr '[[:cntrl:]]' -- "$dir"; and set dir ''
  printf '\033]633;P;AnyTermIdentity=%s;%s\007\033]633;P;Cwd=%s\007\033]133;A\007' "$__anyterm_uid" "$__anyterm_user" (string replace -a '\\' '\\\\' -- "$dir")
end
functions --copy fish_prompt __anyterm_original_prompt
function fish_prompt
  __anyterm_original_prompt
  printf '\033]133;B\007'
end
"#;
            let flags = if automatic { "-il" } else { "-i" };
            format!("exec fish {flags} -C {}", quote(&bind(script)))
        }
    }
}

#[tauri::command]
pub(crate) fn redact_terminal_block(text: String) -> String {
    let text = crate::terminal_context::redact(&text);
    text[..text.floor_char_boundary(11 * 1024)].to_owned()
}

#[cfg(not(target_env = "ohos"))]
#[tauri::command]
pub(crate) fn request_terminal_notifications(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_notification::{NotificationExt, PermissionState};
    match app.notification().request_permission() {
        Ok(PermissionState::Granted) => Ok(()),
        _ => Err("NOTIFICATION_DENIED".into()),
    }
}

#[cfg(not(target_env = "ohos"))]
#[tauri::command]
pub(crate) fn notify_terminal_completion(
    app: tauri::AppHandle,
    title: String,
) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    app.notification()
        .builder()
        .title("AnyTerm")
        .body(title.chars().take(128).collect::<String>())
        .show()
        .map_err(|_| "NOTIFICATION_FAILED".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_detection_requires_an_unambiguous_supported_interpreter() {
        for (report, expected) in [
            ("AnyTerm|/bin/bash|5.2.15(1)-release|||", Some(Shell::Bash)),
            ("AnyTerm|/bin/bash|4.4.0|||", Some(Shell::Bash)),
            ("AnyTerm|/bin/zsh||5.9||", Some(Shell::Zsh)),
            ("AnyTerm|/usr/bin/fish|||3.7.1|", Some(Shell::Fish)),
            (
                r"AnyTerm|||||C:\Program Files\PowerShell\7",
                Some(Shell::Pwsh),
            ),
            ("AnyTerm|/bin/bash|3.2.57|||", None),
            ("AnyTerm|/bin/sh|5.2|||", None),
            ("AnyTerm|/bin/bash||||", None),
            ("banner\nAnyTerm|/bin/bash|5.2|||", None),
            ("AnyTerm|/bin/bash;echo bad|5.2|||", None),
        ] {
            assert_eq!(detected_shell(report), expected);
        }
    }

    #[test]
    fn shell_reports_are_process_local() {
        for shell in [Shell::Bash, Shell::Zsh, Shell::Fish] {
            let script = launch(shell, uuid::Uuid::nil(), false);
            assert!(script.contains("P;AnyTermIdentity=00000000000000000000000000000000;"));
            assert!(script.contains("P;Cwd="));
            assert!(script.contains("id -un"));
            assert!(script.contains("[[:cntrl:]]"));
        }
        let cmd = launch(Shell::Pwsh, uuid::Uuid::nil(), false);
        let encoded = cmd
            .strip_prefix("pwsh -NoLogo -NoExit -EncodedCommand ")
            .unwrap();
        let decoded = data_encoding::BASE64.decode(encoded.as_bytes()).unwrap();
        let script = String::from_utf16(
            &decoded
                .chunks_exact(2)
                .map(|v| u16::from_le_bytes([v[0], v[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert!(script.contains("P;AnyTermIdentity=00000000000000000000000000000000;"));
        assert!(script.contains("& $global:AnyTermPrompt"));
        assert!(!script.contains("$PROFILE"));
    }

    #[tokio::test]
    #[ignore = "requires an isolated Linux SSH fixture with bash, zsh, fish and tmux"]
    async fn shell_markers_and_reattach() {
        let auth = crate::AuthArgs {
            host: "127.0.0.1".into(),
            port: std::env::var("ANYTERM_TEST_SSH_PORT")
                .unwrap()
                .parse()
                .unwrap(),
            username: "anytermtest".into(),
        };
        let known = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let handle = crate::connect_authenticated(known.clone(), auth, None, async move {
            Ok(std::env::var("ANYTERM_TEST_SSH_PASSWORD").unwrap().into())
        })
        .await
        .unwrap();
        std::fs::remove_file(known).unwrap();
        async fn wait_for(
            channel: &mut russh::Channel<russh::client::Msg>,
            needle: &str,
        ) -> String {
            let mut result = String::new();
            let waited = tokio::time::timeout(Duration::from_secs(6), async {
                while let Some(message) = channel.wait().await {
                    if let ChannelMsg::Data { data } = message {
                        result.push_str(&String::from_utf8_lossy(&data));
                        // Fish probes the terminal before drawing its first prompt.
                        if data.windows(4).any(|s| s == b"\x1b[0c") {
                            channel.data(&b"\x1b[?1;2c"[..]).await.unwrap();
                        }
                        if result.contains(needle) {
                            return true;
                        }
                    }
                }
                false
            })
            .await;
            assert!(waited.unwrap_or(false), "Expected {needle:?} in {result:?}");
            result
        }
        async fn open(
            handle: &Handle<ForwardingHandler>,
            cmd: String,
        ) -> russh::Channel<russh::client::Msg> {
            let mut channel = handle.channel_open_session().await.unwrap();
            channel
                .request_pty(true, "xterm-256color", 120, 32, 0, 0, &[])
                .await
                .unwrap();
            assert!(matches!(channel.wait().await, Some(ChannelMsg::Success)));
            channel.exec(true, cmd).await.unwrap();
            channel
        }
        let auto = detect(&handle).await.expect("supported login shell");
        let mut channel = open(&handle, launch(auto, uuid::Uuid::nil(), true)).await;
        let output = wait_for(&mut channel, "\x1b]133;B").await;
        assert!(output.contains("P;AnyTermIdentity=00000000000000000000000000000000;"));
        assert!(output.contains(";anytermtest\x07"));
        assert!(output.contains("P;Cwd=/"));
        channel.data(&b"cd /tmp\r"[..]).await.unwrap();
        wait_for(&mut channel, "P;Cwd=/tmp\x07").await;
        channel.close().await.unwrap();

        for shell in [Shell::Bash, Shell::Zsh, Shell::Fish] {
            let mut channel = open(&handle, launch(shell, uuid::Uuid::nil(), false)).await;
            let prompt = wait_for(&mut channel, "\x1b]133;B").await;
            assert!(prompt.contains("\x1b]133;A"), "{prompt:?}");
            assert!(prompt.contains("\x1b]633;P;AnyTermIdentity="));
            assert!(prompt.contains(";anytermtest\x07"));
            channel
                .data(&b"cd /tmp; echo sample; false\r"[..])
                .await
                .unwrap();
            let output = wait_for(&mut channel, "\x1b]633;P;Cwd=/tmp").await;
            assert!(
                output.contains("\x1b]133;C") && output.contains("\x1b]133;D;1"),
                "{output:?}"
            );
            let dir = format!("at-{}\\x3b", uuid::Uuid::new_v4());
            let create = format!("mkdir '{dir}' && cd '{dir}'\r");
            channel.data(create.as_bytes()).await.unwrap();
            let escaped = dir.replace('\\', "\\\\");
            wait_for(&mut channel, &format!("\x1b]633;P;Cwd=/tmp/{escaped}\x07")).await;
            let cleanup = format!("cd ..; rmdir '{dir}'\r");
            channel.data(cleanup.as_bytes()).await.unwrap();
            wait_for(&mut channel, "\x1b]133;D;0").await;
            channel.data(&b"exit\r"[..]).await.unwrap();
            let _ = channel.close().await;
        }
        let mut target = discover(&handle, true).await.unwrap().remove(0);
        let mut channel = open(&handle, attach(&handle, &target).await.unwrap()).await;
        wait_for(&mut channel, "\x1b[").await;
        channel
            .data(&b"export AT_CHECK=continuity\r"[..])
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        channel.close().await.unwrap();
        let mut second = open(&handle, attach(&handle, &target).await.unwrap()).await;
        wait_for(&mut second, "\x1b[").await;
        second.data(&b"echo OK-$AT_CHECK\r"[..]).await.unwrap();
        wait_for(&mut second, "OK-continuity").await;
        target.created += 1;
        assert_eq!(attach(&handle, &target).await.unwrap_err(), MISSING);
        second.data(&b"exit\r"[..]).await.unwrap();
    }

    #[test]
    fn tmux_fields_are_typed() {
        assert_eq!(parse("AT:$12:454:1987:2:build one's").unwrap().id, 12);
        assert!(parse("AT:$x:2:3:4:test").is_none());
        assert!(parse("motd").is_none());
    }
}
