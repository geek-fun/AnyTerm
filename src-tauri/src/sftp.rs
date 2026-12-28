use crate::{storage, SshSessions, CONNECT_TIMEOUT};
use data_studio_agent::net::{russh, ssh::SshChain};
use russh_sftp::{
    client::{error::Error as SftpError, SftpSession},
    protocol::{FileAttributes, StatusCode},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};
use tauri::{AppHandle, State};
use tokio::sync::Mutex;

mod copy;
pub(crate) mod queue;

pub(crate) const SCHEMA: &str = "
CREATE TABLE sftp_bookmarks (
    host_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    PRIMARY KEY (host_id, path)
);
CREATE TABLE sftp_transfers (id TEXT PRIMARY KEY, job TEXT NOT NULL);
";

pub(crate) struct Transport(pub Arc<SshChain>);

impl Drop for Transport {
    fn drop(&mut self) {
        let chain = self.0.clone();
        tauri::async_runtime::spawn(async move { chain.disconnect().await });
    }
}

#[derive(Clone)]
struct Host {
    id: String,
    label: String,
    transport: Arc<Transport>,
}

#[derive(Default)]
pub(crate) struct Runtime {
    browsers: Mutex<HashMap<String, (Host, crate::hosts::HostIdentity)>>,
    queue: Mutex<queue::Queue>,
}

fn require_file_access(app: &AppHandle) -> Result<(), String> {
    // Do not let a foreground request reuse a retained SSH transport while locked.
    #[cfg(mobile)]
    crate::storage::with(app, |storage| storage.require_unlocked()).map_err(str::to_owned)?;
    #[cfg(desktop)]
    let _ = app;
    Ok(())
}

async fn browser(app: &AppHandle, runtime: &Runtime, tab: &str) -> Result<Host, String> {
    require_file_access(app)?;
    runtime
        .browsers
        .lock()
        .await
        .get(tab)
        .map(|(host, _)| host.clone())
        .ok_or_else(|| "SFTP_SESSION_CLOSED".into())
}

async fn live_host(sessions: &SshSessions, session_id: &str) -> Result<Host, String> {
    let sessions = sessions.0.lock().await;
    let session = sessions.get(session_id).ok_or("SFTP_SESSION_CLOSED")?;
    file_host(session)
}

fn file_host(session: &crate::SshSession) -> Result<Host, String> {
    Ok(Host {
        id: session.connection_id.clone(),
        label: session.host_identity.label(),
        transport: session.files.clone().ok_or("SFTP_SESSION_CLOSED")?,
    })
}

async fn subsystem(
    transport: &Transport,
) -> Result<russh::ChannelStream<russh::client::Msg>, String> {
    tokio::time::timeout(CONNECT_TIMEOUT, async {
        let mut channel = transport
            .0
            .session()
            .channel_open_session()
            .await
            .map_err(detail)?;
        channel
            .request_subsystem(true, "sftp")
            .await
            .map_err(detail)?;
        loop {
            match channel.wait().await {
                Some(russh::ChannelMsg::Success) => return Ok(channel.into_stream()),
                Some(russh::ChannelMsg::Failure | russh::ChannelMsg::Close) | None => {
                    let _ = channel.close().await;
                    return Err("SFTP_SUBSYSTEM_UNAVAILABLE".into());
                }
                _ => {}
            }
        }
    })
    .await
    .map_err(|_| "SFTP_SUBSYSTEM_UNAVAILABLE")?
}

async fn connect(host: &Host) -> Result<SftpSession, String> {
    SftpSession::new(subsystem(&host.transport).await?)
        .await
        .map_err(detail)
}

fn detail(error: impl std::fmt::Display) -> String {
    format!("SFTP_IO: {error}")
}

fn valid_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains(['/', '\0'])
}

fn checked_path(path: &str) -> Result<&str, String> {
    if !path.starts_with('/')
        || path.len() > 8192
        || path.contains('\0')
        || (path != "/" && !path[1..].split('/').all(valid_name))
    {
        return Err("SFTP_INVALID_PATH".into());
    }
    Ok(path)
}

fn child_path(dir: &str, name: &str) -> Result<String, String> {
    checked_path(dir)?;
    if !valid_name(name) {
        return Err("SFTP_INVALID_PATH".into());
    }
    Ok(format!("{}/{name}", dir.trim_end_matches('/')))
}

fn missing(error: &SftpError) -> bool {
    matches!(error, SftpError::Status(status) if status.status_code == StatusCode::NoSuchFile)
}

async fn regular(sftp: &SftpSession, path: &str) -> Result<FileAttributes, String> {
    let attrs = sftp.symlink_metadata(path).await.map_err(detail)?;
    if !attrs.is_regular() {
        return Err("SFTP_REGULAR_FILE_REQUIRED".into());
    }
    Ok(attrs)
}

async fn live_host_verified(
    sessions: &SshSessions,
    connection_id: &str,
    identity: &crate::hosts::HostIdentity,
    session_id: &str,
) -> Result<Host, String> {
    let sessions = sessions.0.lock().await;
    let session = sessions
        .get(session_id)
        .filter(|s| s.connection_id == connection_id && &s.host_identity == identity)
        .ok_or("SFTP_SESSION_CLOSED")?;
    Ok(Host {
        id: session.connection_id.clone(),
        label: session.host_identity.label(),
        transport: session.files.clone().ok_or("SFTP_SESSION_CLOSED")?,
    })
}

pub(crate) async fn list_for_session(
    sessions: &SshSessions,
    connection_id: &str,
    identity: &crate::hosts::HostIdentity,
    session_id: &str,
    path: Option<String>,
) -> Result<Directory, String> {
    let host = live_host_verified(sessions, connection_id, identity, session_id).await?;
    let sftp = connect(&host).await?;
    let path = match path {
        Some(path) if !path.trim().is_empty() => checked_path(path.trim())?.to_owned(),
        _ => sftp.canonicalize(".").await.map_err(detail)?.to_string(),
    };
    checked_path(&path)?;
    let mut entries = Vec::new();
    for entry in sftp.read_dir(path.as_str()).await.map_err(detail)? {
        let name = entry.file_name().to_string();
        if !valid_name(&name) || name.starts_with(".anyterm-part-") {
            continue;
        }
        let attrs = entry.metadata();
        let kind = if attrs.is_dir() {
            "directory"
        } else if attrs.is_regular() {
            "file"
        } else if attrs.is_symlink() {
            "link"
        } else {
            "other"
        };
        entries.push(Entry {
            name,
            kind,
            size: attrs.size,
            mode: attrs.permissions.map(|mode| mode & 0o7777),
            modified: attrs.mtime,
        });
        if entries.len() >= 200 {
            break;
        }
    }
    Ok(Directory { path, entries })
}

pub(crate) async fn read_text_for_session(
    sessions: &SshSessions,
    connection_id: &str,
    identity: &crate::hosts::HostIdentity,
    session_id: &str,
    path: &str,
) -> Result<Document, String> {
    let host = live_host_verified(sessions, connection_id, identity, session_id).await?;
    copy::read_document(&host, checked_path(path.trim())?).await
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct FileWrite {
    pub path: String,
    content: String,
    revision: Option<String>,
}

impl FileWrite {
    pub(crate) fn parse(args: &serde_json::Value) -> Result<Self, String> {
        let write: Self = serde_json::from_value(args.clone()).map_err(|_| "SFTP_INVALID_WRITE")?;
        checked_path(&write.path)?;
        if write.path.trim() != write.path
            || write.path.chars().any(char::is_control)
            || write.content.contains('\0')
            || write.revision.as_deref() == Some("")
        {
            return Err("SFTP_INVALID_WRITE".into());
        }
        // Keep the complete proposed replacement visible in the approval card.
        if write.content.len() > 64 * 1024 {
            return Err("SFTP_EDITOR_TOO_LARGE".into());
        }
        Ok(write)
    }
}

pub(crate) async fn write_text_for_session(
    runtime: &Runtime,
    sessions: &SshSessions,
    connection_id: &str,
    identity: &crate::hosts::HostIdentity,
    session_id: &str,
    write: FileWrite,
    allowed: &(impl Fn() -> bool + Sync),
) -> Result<Document, String> {
    use russh_sftp::protocol::OpenFlags;
    use tokio::io::AsyncWriteExt;
    let host = live_host_verified(sessions, connection_id, identity, session_id).await?;
    let _reservation = runtime
        .queue
        .lock()
        .await
        .reserve_write(&host, &write.path)?;
    if let Some(revision) = write.revision {
        return copy::save_document_checked(&host, &write.path, write.content, revision, allowed)
            .await;
    }
    // No revision means create only. Never turn a reviewed creation into an overwrite.
    let sftp = connect(&host).await?;
    if !allowed() {
        return Err("SFTP_ACCESS_REVOKED".into());
    }
    let mut file = sftp
        .open_with_flags(
            write.path.as_str(),
            OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE,
        )
        .await
        .map_err(detail)?;
    file.write_all(write.content.as_bytes())
        .await
        .map_err(detail)?;
    file.shutdown().await.map_err(detail)?;
    copy::read_document(&host, &write.path).await
}

#[tauri::command]
pub(crate) async fn sftp_attach(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    sessions: State<'_, SshSessions>,
    tab: String,
    session_id: String,
) -> Result<(), String> {
    require_file_access(&app)?;
    let (host, identity) = {
        let sessions = sessions.0.lock().await;
        let session = sessions.get(&session_id).ok_or("SFTP_SESSION_CLOSED")?;
        (file_host(session)?, session.host_identity.clone())
    };
    let mut browsers = runtime.browsers.lock().await;
    // The editor's draft and revision belong to the original transport identity.
    if let Some((original, bound)) = browsers.get(&tab) {
        if original.id != host.id || bound != &identity {
            return Err("SFTP_RECONNECT_REQUIRED".into());
        }
    }
    browsers.insert(tab, (host, identity));
    Ok(())
}

#[tauri::command]
pub(crate) async fn sftp_detach(runtime: State<'_, Runtime>, tab: String) -> Result<(), String> {
    runtime.browsers.lock().await.remove(&tab);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    name: String,
    kind: &'static str,
    size: Option<u64>,
    mode: Option<u32>,
    modified: Option<u32>,
}

#[derive(Serialize)]
pub(crate) struct Directory {
    path: String,
    entries: Vec<Entry>,
}

#[tauri::command]
pub(crate) async fn sftp_list(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    tab: String,
    path: Option<String>,
) -> Result<Directory, String> {
    let host = browser(&app, &runtime, &tab).await?;
    let sftp = connect(&host).await?;
    let path = match path {
        Some(path) => checked_path(&path)?.to_owned(),
        None => sftp.canonicalize(".").await.map_err(detail)?.to_string(),
    };
    checked_path(&path)?;
    let mut entries = Vec::new();
    for entry in sftp.read_dir(path.as_str()).await.map_err(detail)? {
        let name = entry.file_name().to_string();
        if !valid_name(&name) || name.starts_with(".anyterm-part-") {
            continue;
        }
        let attrs = entry.metadata();
        let kind = if attrs.is_dir() {
            "directory"
        } else if attrs.is_regular() {
            "file"
        } else if attrs.is_symlink() {
            "link"
        } else {
            "other"
        };
        entries.push(Entry {
            name,
            kind,
            size: attrs.size,
            mode: attrs.permissions.map(|mode| mode & 0o7777),
            modified: attrs.mtime,
        });
    }
    Ok(Directory { path, entries })
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Change {
    Mkdir { path: String },
    Rename { path: String, name: String },
    Remove { path: String },
    Chmod { path: String, mode: u32 },
}

#[tauri::command]
pub(crate) async fn sftp_change(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    tab: String,
    change: Change,
) -> Result<(), String> {
    let host = browser(&app, &runtime, &tab).await?;
    let sftp = connect(&host).await?;
    let path = match &change {
        Change::Mkdir { path }
        | Change::Rename { path, .. }
        | Change::Remove { path }
        | Change::Chmod { path, .. } => checked_path(path)?,
    };
    let (parent, name) = path
        .rsplit_once('/')
        .filter(|(_, name)| valid_name(name))
        .ok_or("SFTP_INVALID_PATH")?;
    let queue = runtime.queue.lock().await;
    queue.check_remote(&host, path)?;
    match change {
        Change::Mkdir { .. } => sftp.create_dir(path).await.map_err(detail),
        Change::Rename { ref name, .. } => {
            let target = child_path(if parent.is_empty() { "/" } else { parent }, name)?;
            queue.check_remote(&host, &target)?;
            sftp.rename(path, target).await.map_err(detail)
        }
        Change::Remove { .. } => {
            let attrs = sftp.symlink_metadata(path).await.map_err(detail)?;
            if attrs.is_dir() {
                sftp.remove_dir(path).await.map_err(detail)
            } else {
                sftp.remove_file(path).await.map_err(detail)
            }
        }
        Change::Chmod { mode, .. } => {
            let attrs = sftp.symlink_metadata(path).await.map_err(detail)?;
            if attrs.is_symlink() || mode > 0o7777 || name.starts_with(".anyterm-part-") {
                return Err("SFTP_INVALID_PERMISSIONS".into());
            }
            sftp.set_metadata(
                path,
                FileAttributes {
                    permissions: Some(mode),
                    ..Default::default()
                },
            )
            .await
            .map_err(detail)
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Document {
    pub(crate) text: String,
    pub(crate) revision: String,
}

#[tauri::command]
pub(crate) async fn sftp_read_text(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    tab: String,
    path: String,
) -> Result<Document, String> {
    let host = browser(&app, &runtime, &tab).await?;
    copy::read_document(&host, checked_path(&path)?).await
}

#[tauri::command]
pub(crate) async fn sftp_save_text(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    tab: String,
    path: String,
    text: String,
    revision: String,
) -> Result<Document, String> {
    let host = browser(&app, &runtime, &tab).await?;
    checked_path(&path)?;
    let _reservation = runtime.queue.lock().await.reserve_write(&host, &path)?;
    copy::save_document(&host, &path, text, revision).await
}

fn bookmarks(db: &rusqlite::Connection, host_id: &str) -> storage::Result<Vec<String>> {
    let mut query = db
        .prepare("SELECT path FROM sftp_bookmarks WHERE host_id = ? ORDER BY path")
        .map_err(|_| storage::DB_ERROR)?;
    let paths = query
        .query_map([host_id], |row| row.get(0))
        .map_err(|_| storage::DB_ERROR)?;
    paths
        .collect::<rusqlite::Result<_>>()
        .map_err(|_| storage::DB_ERROR)
}

#[tauri::command]
pub(crate) async fn sftp_bookmarks(app: AppHandle, host_id: String) -> Result<Vec<String>, String> {
    storage::blocking(app, move |store| bookmarks(&store.db, &host_id)).await
}

#[tauri::command]
pub(crate) async fn sftp_set_bookmark(
    app: AppHandle,
    host_id: String,
    path: String,
    saved: bool,
) -> Result<Vec<String>, String> {
    checked_path(&path)?;
    storage::blocking(app, move |store| {
        let sql = if saved {
            "INSERT OR IGNORE INTO sftp_bookmarks (host_id, path) VALUES (?1, ?2)"
        } else {
            "DELETE FROM sftp_bookmarks WHERE host_id = ?1 AND path = ?2"
        };
        store
            .db
            .execute(sql, (&host_id, path))
            .map_err(|_| storage::DB_ERROR)?;
        bookmarks(&store.db, &host_id)
    })
    .await
}

#[cfg(test)]
mod tests;
