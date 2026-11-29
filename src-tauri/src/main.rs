// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::Engine;
use russh::ChannelWriteHalf;
use russh::client::{self, Handle};
use russh::keys::check_known_hosts_path;
use russh::keys::known_hosts::{known_host_keys_path, learn_known_hosts_path};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use tauri::{AppHandle, Emitter, Manager, State, ipc::Channel};
use tokio::sync::Mutex as AsyncMutex;

/// Everything needed to route SSH stream events for one tab.
struct ForwardingHandler {
    session_id: String,
    host: String,
    port: u16,
    known_hosts: PathBuf,
    on_event: Channel<String>,
    app: AppHandle,
    host_key_rejected: Arc<AtomicBool>,
}

impl client::Handler for ForwardingHandler {
    type Error = russh::Error;

    // TOFU host key verification: learn on first connect, block on change.
    // Host certificates are handled uniformly via `.public_key()` (russh wraps
    // the certificate's key), so the same pinning applies to both.
    async fn check_server_key(
        &mut self,
        server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let server_public_key = &server_public_key.public_key();
        let known = match check_known_hosts_path(
            &self.host,
            self.port,
            server_public_key,
            &self.known_hosts,
        ) {
            Ok(matching) => matching,
            // an entry exists for this host but with a different key
            Err(russh::keys::Error::KeyChanged { .. }) => false,
            Err(_) => return Err(russh::Error::CouldNotReadKey),
        };
        if known {
            return Ok(true);
        }
        if known_host_keys_path(&self.host, self.port, &self.known_hosts)?.is_empty() {
            learn_known_hosts_path(&self.host, self.port, server_public_key, &self.known_hosts)?;
            return Ok(true);
        }
        self.host_key_rejected.store(true, Ordering::SeqCst);
        Ok(false)
    }

    // Remote output -> base64 (byte-safe across chunk boundaries) -> webview
    async fn data(
        &mut self,
        _channel: russh::ChannelId,
        data: &[u8],
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let _ = self
            .on_event
            .send(base64::engine::general_purpose::STANDARD.encode(data));
        Ok(())
    }

    // The shell channel closed: tell the tab so it can show a notice.
    async fn channel_close(
        &mut self,
        _channel: russh::ChannelId,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let _ = self.app.emit("ssh-closed", self.session_id.clone());
        Ok(())
    }
}

struct SshSession {
    handle: Arc<Handle<ForwardingHandler>>,
    write: Arc<ChannelWriteHalf<client::Msg>>,
}

#[derive(Default)]
struct SshSessions(AsyncMutex<HashMap<String, SshSession>>);

fn known_hosts_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("SSH_CONNECT_FAILED: cannot resolve app data dir: {e}"))?;
    Ok(dir.join("known_hosts"))
}

#[tauri::command]
async fn ssh_connect(
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    session_id: String,
    host: String,
    port: u16,
    username: String,
    password: String,
    on_event: Channel<String>,
) -> Result<(), String> {
    let known_hosts = known_hosts_path(&app)?;
    let config = Arc::new(client::Config {
        keepalive_interval: Some(std::time::Duration::from_secs(30)),
        keepalive_max: 3,
        ..Default::default()
    });
    let handler = ForwardingHandler {
        session_id: session_id.clone(),
        host: host.clone(),
        port,
        known_hosts,
        on_event,
        app: app.clone(),
        host_key_rejected: Arc::new(AtomicBool::new(false)),
    };
    let key_rejected = handler.host_key_rejected.clone();

    let mut handle = client::connect(config, (host.clone(), port), handler)
        .await
        .map_err(|e| {
            if key_rejected.load(Ordering::SeqCst) {
                format!(
                    "HOST_KEY_CHANGED: the host key presented by {host}:{port} differs from the \
                     one recorded on first connect. The connection was refused for safety. If \
                     you verified the new key, remove the saved entry for this host."
                )
            } else {
                format!("SSH_CONNECT_FAILED: {e}")
            }
        })?;

    let authenticated = handle
        .authenticate_password(username, password)
        .await
        .map_err(|e| format!("SSH_CONNECT_FAILED: {e}"))?;
    if !authenticated.success() {
        return Err("AUTH_FAILED: authorization failed".into());
    }

    let channel = handle
        .channel_open_session()
        .await
        .map_err(|e| format!("SSH_CONNECT_FAILED: {e}"))?;
    channel
        .request_pty(true, "xterm-256color", 80, 24, 0, 0, &[])
        .await
        .map_err(|e| format!("SSH_CONNECT_FAILED: {e}"))?;
    channel
        .request_shell(true)
        .await
        .map_err(|e| format!("SSH_CONNECT_FAILED: {e}"))?;
    let (_, write) = channel.split();

    sessions
        .0
        .lock()
        .await
        .insert(session_id, SshSession { handle: Arc::new(handle), write: Arc::new(write) });
    Ok(())
}

#[tauri::command]
async fn ssh_write(
    sessions: State<'_, SshSessions>,
    session_id: String,
    data: String,
) -> Result<(), String> {
    let session = {
        let map = sessions.0.lock().await;
        map.get(&session_id)
            .map(|s| (Arc::clone(&s.handle), Arc::clone(&s.write)))
    };
    let Some((handle, write)) = session else {
        return Err(format!("SSH_SESSION_NOT_FOUND: {session_id}"));
    };
    // keep the connection's task-loop reference alive for the duration of the write
    let _keep = handle;
    write
        .data(data.as_bytes())
        .await
        .map_err(|e| format!("SSH_WRITE_FAILED: {e}"))
}

#[tauri::command]
async fn ssh_resize(
    sessions: State<'_, SshSessions>,
    session_id: String,
    cols: u32,
    rows: u32,
) -> Result<(), String> {
    let session = {
        let map = sessions.0.lock().await;
        map.get(&session_id)
            .map(|s| (Arc::clone(&s.handle), Arc::clone(&s.write)))
    };
    let Some((handle, write)) = session else {
        return Err(format!("SSH_SESSION_NOT_FOUND: {session_id}"));
    };
    let _keep = handle;
    write
        .window_change(cols, rows, 0, 0)
        .await
        .map_err(|e| format!("SSH_RESIZE_FAILED: {e}"))
}

#[tauri::command]
async fn ssh_disconnect(
    sessions: State<'_, SshSessions>,
    session_id: String,
) -> Result<(), String> {
    let session = sessions.0.lock().await.remove(&session_id);
    if let Some(session) = session {
        let _ = session
            .handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .manage(SshSessions::default())
        .setup(|app| {
            #[cfg(debug_assertions)] // only include this code on debug builds
            {
                let window = app.get_webview_window("main").unwrap();
                window.open_devtools();
                window.close_devtools();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            ssh_connect,
            ssh_write,
            ssh_resize,
            ssh_disconnect
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
