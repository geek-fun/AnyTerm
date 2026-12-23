use crate::storage::{self, AuthMethod, Host, HostDetails, HostTarget};
use serde::{Deserialize, Serialize};
#[cfg(any(desktop, test))]
use std::io::Write;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};
use tauri::AppHandle;
#[cfg(desktop)]
use tauri::Manager;
use tauri_plugin_dialog::DialogExt;
use uuid::Uuid;

mod openssh;
mod putty;

const INVALID: &str = "HOST_IMPORT_INVALID";
const TOO_LARGE: &str = "HOST_IMPORT_TOO_LARGE";
const READ_FAILED: &str = "HOST_IMPORT_READ_FAILED";
const WRITE_FAILED: &str = "HOST_EXPORT_WRITE_FAILED";
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_HOSTS: usize = 10_000;
const VERSION: u32 = 1;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Source {
    OpenSshDefault,
    OpenSshFile,
    PuttyRegistry,
    PuttyFile,
    AnyTermFile,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Archive {
    version: u32,
    hosts: Vec<PortableHost>,
}

// An explicit list of connection settings. Vault and keychain identifiers never enter this format.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PortableHost {
    id: String,
    name: String,
    host: String,
    port: u16,
    username: String,
    auth_method: AuthMethod,
    identity_file: Option<String>,
    agent_socket: Option<String>,
    agent_identity: Option<String>,
    keepalive_seconds: Option<u32>,
    #[serde(default)]
    route_hops: Vec<String>,
    #[serde(default)]
    use_system_proxy: bool,
    #[serde(flatten)]
    details: HostDetails,
}

impl PortableHost {
    fn new(name: String, host: String, port: u16, username: String) -> Self {
        Self {
            id: name.clone(),
            name,
            host,
            port,
            username,
            auth_method: AuthMethod::Agent,
            identity_file: None,
            agent_socket: None,
            agent_identity: None,
            keepalive_seconds: None,
            route_hops: Vec::new(),
            use_system_proxy: false,
            details: HostDetails::default(),
        }
    }

    fn from_saved(host: Host, username: String, ids: &HashMap<String, String>) -> Self {
        let target = host.target;
        let mut details = host.details;
        details.ssh_options.retain(|line| openssh::can_store(line));
        Self {
            id: ids[&host.id].clone(),
            name: host.name,
            host: target.host,
            port: target.port,
            username,
            auth_method: target.auth_method,
            identity_file: target.identity_file,
            agent_socket: target.agent_socket,
            agent_identity: target.agent_identity,
            keepalive_seconds: target.keepalive_seconds,
            route_hops: target
                .route_hops
                .iter()
                .filter_map(|id| ids.get(id).cloned())
                .collect(),
            use_system_proxy: target.use_system_proxy,
            details,
        }
    }
}

impl Archive {
    fn new(hosts: Vec<PortableHost>) -> Self {
        Self {
            version: VERSION,
            hosts,
        }
    }

    fn into_saved(self) -> Result<Vec<Host>, &'static str> {
        if self.version != VERSION {
            return Err("HOST_IMPORT_VERSION");
        }
        if self.hosts.len() > MAX_HOSTS {
            return Err(TOO_LARGE);
        }
        let ids: HashMap<_, _> = self
            .hosts
            .iter()
            .map(|host| (host.id.clone(), Uuid::new_v4().to_string()))
            .collect();
        if ids.len() != self.hosts.len() {
            return Err(INVALID);
        }
        self.hosts
            .into_iter()
            .map(|mut host| {
                let has_text =
                    |value: &str| !value.trim().is_empty() && !value.contains(['\r', '\n', '\0']);
                if !has_text(&host.id)
                    || !has_text(&host.name)
                    || !has_text(&host.host)
                    || host.username.contains(['\r', '\n', '\0'])
                    || host.port == 0
                    || host.keepalive_seconds.is_some_and(|seconds| seconds < 5)
                {
                    return Err(INVALID);
                }
                let mut seen = HashSet::new();
                let route_hops = host
                    .route_hops
                    .iter()
                    .map(|hop| {
                        if *hop == host.id || !seen.insert(hop) {
                            return Err(INVALID);
                        }
                        ids.get(hop).cloned().ok_or(INVALID)
                    })
                    .collect::<Result<_, _>>()?;
                host.details
                    .ssh_options
                    .retain(|line| openssh::can_store(line));
                Ok(Host {
                    id: ids[&host.id].clone(),
                    name: host.name,
                    target: HostTarget {
                        host: host.host,
                        port: host.port,
                        username: host.username,
                        secret_id: None,
                        auth_method: host.auth_method,
                        identity_file: host.identity_file,
                        agent_socket: host.agent_socket,
                        agent_identity: host.agent_identity,
                        keepalive_seconds: host.keepalive_seconds,
                        route_hops,
                        use_system_proxy: host.use_system_proxy,
                    }
                    .normalized(),
                    details: host.details,
                })
            })
            .collect()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Sources {
    putty_registry: bool,
}

#[tauri::command]
pub(crate) fn host_import_sources() -> Sources {
    Sources {
        putty_registry: cfg!(windows),
    }
}

pub(crate) fn file_dialog(app: &AppHandle) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    let dialog = app.dialog().file();
    #[cfg(mobile)]
    return dialog;
    #[cfg(desktop)]
    match app.get_webview_window("main") {
        Some(window) => dialog.set_parent(&window),
        None => dialog,
    }
}

fn local_ssh_config() -> Result<PathBuf, &'static str> {
    Ok(dirs::home_dir()
        .ok_or(READ_FAILED)?
        .join(".ssh")
        .join("config"))
}

fn read_source(path: &Path) -> Result<Vec<u8>, &'static str> {
    if !path.metadata().map_err(|_| READ_FAILED)?.is_file() {
        return Err(READ_FAILED);
    }
    read_limited(File::open(path).map_err(|_| READ_FAILED)?)
}

fn read_limited(file: impl Read) -> Result<Vec<u8>, &'static str> {
    let mut contents = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut contents)
        .map_err(|_| READ_FAILED)?;
    if contents.len() as u64 > MAX_FILE_BYTES {
        return Err(TOO_LARGE);
    }
    Ok(contents)
}

fn as_utf8(bytes: &[u8]) -> Result<&str, &'static str> {
    std::str::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes))
        .map_err(|_| INVALID)
}

fn parse_file(path: &Path, source: Source) -> Result<Archive, &'static str> {
    match source {
        Source::OpenSshDefault | Source::OpenSshFile => Ok(Archive::new(openssh::read(path)?)),
        Source::PuttyFile => Ok(Archive::new(putty::parse(&read_source(path)?)?)),
        Source::AnyTermFile => {
            serde_json::from_str(as_utf8(&read_source(path)?)?).map_err(|_| INVALID)
        }
        Source::PuttyRegistry => Err(INVALID),
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Alias {
    host: String,
    host_name: String,
    port: u16,
    user: String,
    identity_file: Option<String>,
    keepalive_seconds: Option<u32>,
    ssh_options: Vec<String>,
}

#[tauri::command]
pub(crate) async fn list_ssh_config_hosts() -> Result<Vec<Alias>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = local_ssh_config()?;
        if !path.try_exists().map_err(|_| READ_FAILED)? {
            return Ok(Vec::new());
        }
        Ok(parse_file(&path, Source::OpenSshDefault)?
            .hosts
            .into_iter()
            .map(|host| Alias {
                host: host.name,
                host_name: host.host,
                port: host.port,
                user: host.username,
                identity_file: host.identity_file,
                keepalive_seconds: host.keepalive_seconds,
                ssh_options: host.details.ssh_options,
            })
            .collect())
    })
    .await
    .map_err(|_| READ_FAILED)?
    .map_err(str::to_owned)
}

#[tauri::command]
pub(crate) async fn preview_host_import(
    app: AppHandle,
    source: Source,
) -> Result<Option<Archive>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let archive = match source {
            Source::OpenSshDefault => {
                let path = local_ssh_config()?;
                match path.try_exists().map_err(|_| READ_FAILED)? {
                    false => Archive::new(Vec::new()),
                    true => parse_file(&path, source)?,
                }
            }
            Source::PuttyRegistry => Archive::new(putty::read_registry()?),
            _ => {
                let mut dialog = file_dialog(&app);
                dialog = match source {
                    Source::AnyTermFile => dialog.add_filter("AnyTerm", &["json"]),
                    Source::PuttyFile => dialog.add_filter("PuTTY", &["reg"]),
                    _ => dialog,
                };
                let Some(path) = dialog.blocking_pick_file() else {
                    return Ok(None);
                };
                #[cfg(desktop)]
                let archive = parse_file(&path.into_path().map_err(|_| READ_FAILED)?, source)?;
                #[cfg(mobile)]
                let archive = {
                    let (file, _access) =
                        crate::mobile_files::open(&app, &path, false).map_err(|_| READ_FAILED)?;
                    let data = read_limited(file)?;
                    // Do not resolve OpenSSH includes outside the document grant.
                    match source {
                        Source::OpenSshFile => Archive::new(openssh::parse(as_utf8(&data)?)?),
                        Source::PuttyFile => Archive::new(putty::parse(&data)?),
                        Source::AnyTermFile => {
                            serde_json::from_str(as_utf8(&data)?).map_err(|_| INVALID)?
                        }
                        _ => return Err(INVALID),
                    }
                };
                archive
            }
        };
        if archive.version != VERSION {
            return Err("HOST_IMPORT_VERSION");
        }
        if archive.hosts.len() > MAX_HOSTS {
            return Err(TOO_LARGE);
        }
        Ok(Some(archive))
    })
    .await
    .map_err(|_| READ_FAILED)?
    .map_err(str::to_owned)
}

#[tauri::command]
pub(crate) async fn import_hosts(app: AppHandle, archive: Archive) -> Result<Vec<Host>, String> {
    let hosts = storage::blocking(app.clone(), move |storage| {
        storage.write_hosts(archive.into_saved()?)?;
        storage.hosts()
    })
    .await?;
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(hosts)
}

#[tauri::command]
pub(crate) async fn export_hosts(app: AppHandle) -> Result<Option<usize>, String> {
    let archive = storage::blocking(app.clone(), |storage| {
        let hosts = storage.hosts()?;
        if hosts.len() > MAX_HOSTS {
            return Err(TOO_LARGE);
        }
        let ids = hosts
            .iter()
            .enumerate()
            .map(|(index, host)| (host.id.clone(), (index + 1).to_string()))
            .collect();
        let hosts = hosts
            .into_iter()
            .map(|host| {
                let username = storage.export_username(&host.target)?;
                Ok(PortableHost::from_saved(host, username, &ids))
            })
            .collect::<Result<_, &'static str>>()?;
        Ok(Archive::new(hosts))
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = file_dialog(&app)
            .add_filter("AnyTerm", &["json"])
            .set_file_name("anyterm-hosts.json")
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let data = serde_json::to_vec_pretty(&archive).map_err(|_| WRITE_FAILED)?;
        if data.len() as u64 > MAX_FILE_BYTES {
            return Err(TOO_LARGE);
        }
        #[cfg(mobile)]
        crate::mobile_files::export(&app, &path, data.as_slice()).map_err(|_| WRITE_FAILED)?;
        #[cfg(desktop)]
        {
            let path = path.into_path().map_err(|_| WRITE_FAILED)?;
            let dir = path.parent().ok_or(WRITE_FAILED)?;
            // Write in the destination directory so a failed export leaves an existing file intact.
            let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| WRITE_FAILED)?;
            temp.write_all(&data).map_err(|_| WRITE_FAILED)?;
            temp.as_file().sync_all().map_err(|_| WRITE_FAILED)?;
            temp.persist(path).map_err(|_| WRITE_FAILED)?;
        }
        Ok(Some(archive.hosts.len()))
    })
    .await
    .map_err(|_| WRITE_FAILED)?
    .map_err(str::to_owned)
}

fn local_username() -> String {
    std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default()
}

#[cfg(test)]
mod tests;
