use crate::storage::{
    self,
    unified::{ConnectionProtocol, ConnectionRecord, DesktopPreferences, HostRecord},
    AuthMethod, Host, HostDetails, HostTarget,
};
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
#[cfg(not(target_env = "ohos"))]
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
const UNIFIED_VERSION: u32 = 2;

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

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PortableConnection {
    id: String,
    #[serde(default)]
    label: String,
    protocol: ConnectionProtocol,
    #[serde(default)]
    host_override: Option<String>,
    port: u16,
    #[serde(default)]
    username: String,
    #[serde(default)]
    auth_method: AuthMethod,
    #[serde(default)]
    identity_file: Option<String>,
    #[serde(default)]
    agent_socket: Option<String>,
    #[serde(default)]
    agent_identity: Option<String>,
    #[serde(default)]
    keepalive_seconds: Option<u32>,
    #[serde(default)]
    route_hops: Vec<String>,
    #[serde(default)]
    use_system_proxy: bool,
    #[serde(default)]
    ssh_options: Vec<String>,
    #[serde(default)]
    ai_prompt: Option<String>,
    #[serde(default)]
    desktop_tls: bool,
    #[serde(default = "default_portable_resolution")]
    desktop_resolution: String,
    #[serde(default)]
    desktop_ssh_connection_id: Option<String>,
    #[serde(default)]
    desktop_preferences: DesktopPreferences,
}

fn default_portable_resolution() -> String {
    "1920x1080".to_owned()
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
    #[serde(default)]
    connections: Vec<PortableConnection>,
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
            connections: Vec::new(),
            details: HostDetails::default(),
        }
    }

    #[cfg(test)]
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
            connections: Vec::new(),
            details,
        }
    }

    fn from_host_record(
        host: HostRecord,
        host_id: String,
        conn_ids: &HashMap<String, String>,
        usernames: &HashMap<String, String>,
    ) -> Self {
        let first_ssh = host
            .connections
            .iter()
            .find(|c| c.protocol == ConnectionProtocol::Ssh);
        let fallback_port = first_ssh
            .or_else(|| host.connections.first())
            .map_or(22, |c| c.port);
        let fallback_user = first_ssh
            .and_then(|c| usernames.get(&c.id).cloned())
            .or_else(|| {
                host.connections
                    .first()
                    .and_then(|c| usernames.get(&c.id).cloned())
            })
            .unwrap_or_default();
        let connections = host
            .connections
            .iter()
            .map(|c| {
                let mut ssh_options = c.ssh_options.clone();
                ssh_options.retain(|line| openssh::can_store(line));
                PortableConnection {
                    id: conn_ids[&c.id].clone(),
                    label: c.label.clone(),
                    protocol: c.protocol,
                    host_override: c.host_override.clone(),
                    port: c.port,
                    username: usernames
                        .get(&c.id)
                        .cloned()
                        .unwrap_or_else(|| c.username.clone()),
                    auth_method: c.auth_method,
                    identity_file: c.identity_file.clone(),
                    agent_socket: c.agent_socket.clone(),
                    agent_identity: c.agent_identity.clone(),
                    keepalive_seconds: c.keepalive_seconds,
                    route_hops: c
                        .route_hops
                        .iter()
                        .filter_map(|hop| conn_ids.get(hop).cloned())
                        .collect(),
                    use_system_proxy: c.use_system_proxy,
                    ssh_options,
                    ai_prompt: c.ai_prompt.clone(),
                    desktop_tls: c.desktop_tls,
                    desktop_resolution: c.desktop_resolution.clone(),
                    desktop_ssh_connection_id: c
                        .desktop_ssh_connection_id
                        .as_ref()
                        .and_then(|id| conn_ids.get(id).cloned()),
                    desktop_preferences: c.desktop_preferences.clone(),
                }
            })
            .collect();
        let route_hops = first_ssh
            .map(|c| {
                c.route_hops
                    .iter()
                    .filter_map(|hop| conn_ids.get(hop).cloned())
                    .collect()
            })
            .unwrap_or_default();
        Self {
            id: host_id,
            name: host.name,
            host: host.address,
            port: fallback_port,
            username: fallback_user,
            auth_method: first_ssh.map_or(AuthMethod::Password, |c| c.auth_method),
            identity_file: first_ssh.and_then(|c| c.identity_file.clone()),
            agent_socket: first_ssh.and_then(|c| c.agent_socket.clone()),
            agent_identity: first_ssh.and_then(|c| c.agent_identity.clone()),
            keepalive_seconds: first_ssh.and_then(|c| c.keepalive_seconds),
            route_hops,
            use_system_proxy: first_ssh.is_some_and(|c| c.use_system_proxy),
            connections,
            details: HostDetails {
                group: host.group,
                tags: host.tags,
                color: host.color,
                icon: host.icon,
                ssh_options: Vec::new(),
                ai_prompt: None,
                ai_permissions: None,
                host_id: None,
                host_name: None,
                label: None,
                environment: host.environment,
                operating_system: host.operating_system,
                repair_issue: None,
            },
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

    fn new_unified(hosts: Vec<PortableHost>) -> Self {
        Self {
            version: UNIFIED_VERSION,
            hosts,
        }
    }

    fn validate(&self) -> Result<(), &'static str> {
        use crate::storage::unified::valid_metadata;
        if !matches!(self.version, VERSION | UNIFIED_VERSION) {
            return Err("HOST_IMPORT_VERSION");
        }
        if self.hosts.len() > MAX_HOSTS {
            return Err(TOO_LARGE);
        }
        // Preview selection and route remapping both rely on unique archive IDs.
        let ids: HashSet<_> = self.hosts.iter().map(|host| &host.id).collect();
        if ids.len() != self.hosts.len() {
            return Err(INVALID);
        }
        let mut all_conn_ids: HashSet<&str> = HashSet::new();
        let mut ssh_ids = HashSet::new();
        for host in &self.hosts {
            if self.version == VERSION {
                if !all_conn_ids.insert(&host.id) {
                    return Err(INVALID);
                }
                ssh_ids.insert(host.id.as_str());
            } else {
                for conn in &host.connections {
                    if conn.protocol == ConnectionProtocol::Ssh {
                        ssh_ids.insert(conn.id.as_str());
                    }
                    if !all_conn_ids.insert(&conn.id) {
                        return Err(INVALID);
                    }
                }
            }
        }
        let has_text =
            |value: &str| !value.trim().is_empty() && !value.contains(['\r', '\n', '\0']);
        for host in &self.hosts {
            if !has_text(&host.id)
                || !has_text(&host.name)
                || (!has_text(&host.host)
                    && (self.version == VERSION || host.connections.is_empty()))
                || (self.version == VERSION && !host.connections.is_empty())
                || !valid_metadata(&host.host, 255)
                || !valid_metadata(&host.name, 256)
                || !valid_metadata(&host.username, 256)
                || host
                    .details
                    .environment
                    .as_deref()
                    .is_some_and(|v| !valid_metadata(v, 128))
                || host
                    .details
                    .operating_system
                    .as_deref()
                    .is_some_and(|v| !valid_metadata(v, 128))
            {
                return Err(INVALID);
            }
            if self.version == VERSION {
                let mut seen = HashSet::new();
                if host.port == 0
                    || host.keepalive_seconds.is_some_and(|seconds| seconds < 5)
                    || host.route_hops.iter().any(|hop| {
                        *hop == host.id || !ssh_ids.contains(hop.as_str()) || !seen.insert(hop)
                    })
                {
                    return Err(INVALID);
                }
            } else {
                for conn in &host.connections {
                    let mut seen = HashSet::new();
                    let effective_host = conn
                        .host_override
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(&host.host);
                    if !has_text(&conn.id)
                        || !has_text(effective_host)
                        || !valid_metadata(&conn.username, 256)
                        || !valid_metadata(&conn.label, 128)
                        || conn
                            .host_override
                            .as_deref()
                            .is_some_and(|v| !valid_metadata(v, 255))
                        || conn.port == 0
                        || conn.keepalive_seconds.is_some_and(|seconds| seconds < 5)
                        || conn.route_hops.iter().any(|hop| {
                            *hop == conn.id || !ssh_ids.contains(hop.as_str()) || !seen.insert(hop)
                        })
                        || conn.desktop_ssh_connection_id.as_deref().is_some_and(|id| {
                            !ssh_ids.contains(id)
                                || conn.protocol == ConnectionProtocol::Ssh
                                || effective_host != "127.0.0.1"
                        })
                    {
                        return Err(INVALID);
                    }
                }
            }
        }
        Ok(())
    }

    #[cfg(test)]
    fn into_saved(self) -> Result<Vec<Host>, &'static str> {
        self.validate()?;
        let ids: HashMap<_, _> = self
            .hosts
            .iter()
            .map(|host| (host.id.clone(), Uuid::new_v4().to_string()))
            .collect();
        let hosts = self
            .hosts
            .into_iter()
            .map(|mut host| {
                let route_hops = host.route_hops.iter().map(|hop| ids[hop].clone()).collect();
                host.details
                    .ssh_options
                    .retain(|line| openssh::can_store(line));
                Host {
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
                }
            })
            .collect();
        Ok(hosts)
    }

    pub(crate) fn into_saved_records(self) -> Result<Vec<HostRecord>, &'static str> {
        self.validate()?;
        let mut conn_ids: HashMap<String, String> = HashMap::new();
        for host in &self.hosts {
            if self.version == VERSION {
                conn_ids.insert(host.id.clone(), Uuid::new_v4().to_string());
            } else {
                for conn in &host.connections {
                    conn_ids.insert(conn.id.clone(), Uuid::new_v4().to_string());
                }
            }
        }
        let mut records = Vec::with_capacity(self.hosts.len());
        for mut host in self.hosts {
            let new_host_id = Uuid::new_v4().to_string();
            let connections = if self.version == VERSION {
                host.details
                    .ssh_options
                    .retain(|line| openssh::can_store(line));
                let target = HostTarget {
                    host: host.host.clone(),
                    port: host.port,
                    username: host.username,
                    secret_id: None,
                    auth_method: host.auth_method,
                    identity_file: host.identity_file,
                    agent_socket: host.agent_socket,
                    agent_identity: host.agent_identity,
                    keepalive_seconds: host.keepalive_seconds,
                    route_hops: host
                        .route_hops
                        .iter()
                        .map(|hop| conn_ids[hop].clone())
                        .collect(),
                    use_system_proxy: host.use_system_proxy,
                }
                .normalized();
                vec![ConnectionRecord {
                    id: conn_ids[&host.id].clone(),
                    host_id: new_host_id.clone(),
                    label: String::new(),
                    protocol: ConnectionProtocol::Ssh,
                    host_override: None,
                    effective_host: target.host.clone(),
                    port: target.port,
                    username: target.username,
                    secret_id: None,
                    auth_method: target.auth_method,
                    identity_file: target.identity_file,
                    agent_socket: target.agent_socket,
                    agent_identity: target.agent_identity,
                    route_hops: target.route_hops,
                    use_system_proxy: target.use_system_proxy,
                    keepalive_seconds: target.keepalive_seconds,
                    ssh_options: host.details.ssh_options,
                    ai_prompt: host.details.ai_prompt,
                    ai_permissions: None,
                    desktop_tls: false,
                    desktop_resolution: default_portable_resolution(),
                    desktop_ssh_connection_id: None,
                    desktop_preferences: DesktopPreferences::default(),
                    repair_issue: None,
                    revision: 1,
                    updated_at: 0,
                }]
            } else {
                host.connections
                    .into_iter()
                    .map(|mut conn| {
                        conn.ssh_options.retain(|line| openssh::can_store(line));
                        let eff = conn
                            .host_override
                            .as_deref()
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(&host.host)
                            .to_owned();
                        let target = HostTarget {
                            host: eff.clone(),
                            port: conn.port,
                            username: conn.username,
                            secret_id: None,
                            auth_method: conn.auth_method,
                            identity_file: conn.identity_file,
                            agent_socket: conn.agent_socket,
                            agent_identity: conn.agent_identity,
                            keepalive_seconds: conn.keepalive_seconds,
                            route_hops: conn
                                .route_hops
                                .iter()
                                .map(|hop| conn_ids[hop].clone())
                                .collect(),
                            use_system_proxy: conn.use_system_proxy,
                        }
                        .normalized();
                        ConnectionRecord {
                            id: conn_ids[&conn.id].clone(),
                            host_id: new_host_id.clone(),
                            label: conn.label,
                            protocol: conn.protocol,
                            host_override: conn.host_override,
                            effective_host: eff,
                            port: target.port,
                            username: target.username,
                            secret_id: None,
                            auth_method: target.auth_method,
                            identity_file: target.identity_file,
                            agent_socket: target.agent_socket,
                            agent_identity: target.agent_identity,
                            route_hops: target.route_hops,
                            use_system_proxy: target.use_system_proxy,
                            keepalive_seconds: target.keepalive_seconds,
                            ssh_options: conn.ssh_options,
                            ai_prompt: conn.ai_prompt,
                            ai_permissions: None,
                            desktop_tls: conn.desktop_tls,
                            desktop_resolution: conn.desktop_resolution,
                            desktop_ssh_connection_id: conn
                                .desktop_ssh_connection_id
                                .as_ref()
                                .map(|id| conn_ids[id].clone()),
                            desktop_preferences: conn.desktop_preferences,
                            repair_issue: None,
                            revision: 1,
                            updated_at: 0,
                        }
                    })
                    .collect()
            };
            records.push(HostRecord {
                id: new_host_id,
                name: host.name,
                address: host.host,
                environment: host.details.environment,
                operating_system: host.details.operating_system,
                group: host.details.group,
                tags: host.details.tags,
                color: host.details.color,
                icon: host.details.icon,
                favorite: false,
                managed_device_id: None,
                revision: 1,
                updated_at: 0,
                connections,
            });
        }
        Ok(records)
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

#[cfg(target_env = "ohos")]
pub(crate) use crate::ohos::file_dialog;
#[cfg(not(target_env = "ohos"))]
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
        archive.validate()?;
        Ok(Some(archive))
    })
    .await
    .map_err(|_| READ_FAILED)?
    .map_err(str::to_owned)
}

#[tauri::command]
pub(crate) async fn import_hosts(app: AppHandle, archive: Archive) -> Result<Vec<Host>, String> {
    let hosts = storage::blocking(app.clone(), move |storage| {
        storage.write_host_records(archive.into_saved_records()?)?;
        storage.hosts()
    })
    .await?;
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(hosts)
}

#[tauri::command]
pub(crate) async fn import_host_records(
    app: AppHandle,
    archive: Archive,
) -> Result<Vec<HostRecord>, String> {
    let hosts = storage::blocking(app.clone(), move |storage| {
        storage.write_host_records(archive.into_saved_records()?)?;
        storage.host_records()
    })
    .await?;
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(hosts)
}

fn host_archive(storage: &storage::Storage) -> Result<Archive, &'static str> {
    let hosts = storage.host_records()?;
    if hosts.len() > MAX_HOSTS {
        return Err(TOO_LARGE);
    }
    let mut conn_ids = HashMap::new();
    let mut usernames = HashMap::new();
    let mut conn_index = 0usize;
    for host in &hosts {
        for conn in &host.connections {
            if conn.repair_issue.is_some() {
                return Err("CONNECTION_NEEDS_REPAIR");
            }
            conn_index += 1;
            conn_ids.insert(conn.id.clone(), format!("c{conn_index}"));
            if conn.protocol == ConnectionProtocol::Ssh {
                let target = HostTarget {
                    host: conn.effective_host.clone(),
                    port: conn.port,
                    username: conn.username.clone(),
                    secret_id: conn.secret_id.clone(),
                    auth_method: conn.auth_method,
                    identity_file: conn.identity_file.clone(),
                    agent_socket: conn.agent_socket.clone(),
                    agent_identity: conn.agent_identity.clone(),
                    route_hops: conn.route_hops.clone(),
                    use_system_proxy: conn.use_system_proxy,
                    keepalive_seconds: conn.keepalive_seconds,
                };
                usernames.insert(conn.id.clone(), storage.export_username(&target)?);
            } else {
                let username = match &conn.secret_id {
                    Some(id) => storage::password_account(&storage.db, id, &conn.username)?,
                    None => conn.username.clone(),
                };
                usernames.insert(conn.id.clone(), username);
            }
        }
    }
    let portable = hosts
        .into_iter()
        .enumerate()
        .map(|(index, host)| {
            PortableHost::from_host_record(host, (index + 1).to_string(), &conn_ids, &usernames)
        })
        .collect();
    let archive = Archive::new_unified(portable);
    archive.validate()?;
    Ok(archive)
}

#[cfg(test)]
pub(crate) fn check_roundtrip(storage: &storage::Storage) -> Result<(), &'static str> {
    let data = serde_json::to_vec(&host_archive(storage)?).unwrap();
    let archive: Archive = serde_json::from_slice(&data).unwrap();
    archive.validate()
}

pub(crate) async fn save_export(
    app: AppHandle,
    name: &'static str,
    extension: &'static str,
    data: Vec<u8>,
) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(path) = file_dialog(&app)
            .add_filter("AnyTerm", &[extension])
            .set_file_name(name)
            .blocking_save_file()
        else {
            return Ok(false);
        };
        #[cfg(mobile)]
        crate::mobile_files::export(&app, &path, data.as_slice()).map_err(|_| WRITE_FAILED)?;
        #[cfg(desktop)]
        {
            let path = path.into_path().map_err(|_| WRITE_FAILED)?;
            let dir = path.parent().ok_or(WRITE_FAILED)?;
            // Keep the previous file intact if writing the replacement fails.
            let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| WRITE_FAILED)?;
            temp.write_all(&data).map_err(|_| WRITE_FAILED)?;
            temp.as_file().sync_all().map_err(|_| WRITE_FAILED)?;
            temp.persist(path).map_err(|_| WRITE_FAILED)?;
        }
        Ok::<_, &'static str>(true)
    })
    .await
    .map_err(|_| WRITE_FAILED)?
    .map_err(str::to_owned)
}

#[tauri::command]
pub(crate) async fn export_hosts(app: AppHandle) -> Result<Option<usize>, String> {
    let (count, data) = storage::blocking(app.clone(), |storage| {
        let archive = host_archive(storage)?;
        let data = serde_json::to_vec_pretty(&archive).map_err(|_| WRITE_FAILED)?;
        if data.len() as u64 > MAX_FILE_BYTES {
            return Err(TOO_LARGE);
        }
        Ok((archive.hosts.len(), data))
    })
    .await?;
    Ok(save_export(app, "anyterm-hosts.json", "json", data)
        .await?
        .then_some(count))
}

fn local_username() -> String {
    std::env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default()
}

#[cfg(test)]
mod tests;
