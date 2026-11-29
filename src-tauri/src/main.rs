// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use base64::Engine;
use russh::client::{self, DisconnectReason, Handle};
use russh::keys::check_known_hosts_path;
use russh::keys::known_hosts::{known_host_keys_path, learn_known_hosts_path};
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;
use tauri::{ipc::Channel, AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex as AsyncMutex;

/// Upper bound for the whole connect sequence: TCP, key exchange, auth and shell setup.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Probe an idle connection at this interval and drop it after `KEEPALIVE_MAX` missed probes.
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const KEEPALIVE_MAX: usize = 3;

/// Everything needed to route SSH stream events for one tab.
struct ForwardingHandler {
    session_id: String,
    host: String,
    port: u16,
    known_hosts: PathBuf,
    on_event: Channel<String>,
    app: AppHandle,
    host_key_rejected: Arc<AtomicBool>,
    close: CloseSignal,
}

/// Reports the end of a session to its tab: once per session, and only once the tab owns it
/// (a session that ends earlier is reported through the connect error instead).
#[derive(Clone, Default)]
struct CloseSignal {
    live: Arc<AtomicBool>,
    notified: Arc<AtomicBool>,
}

impl CloseSignal {
    fn set_live(&self) {
        self.live.store(true, Ordering::SeqCst);
    }

    fn notify(&self, app: &AppHandle, session_id: &str) {
        if self.live.load(Ordering::SeqCst) && !self.notified.swap(true, Ordering::SeqCst) {
            let _ = app.emit("ssh-closed", session_id);
        }
    }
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

    // The shell channel closed (e.g. `exit`): tell the tab so it can show a notice.
    async fn channel_close(
        &mut self,
        _channel: russh::ChannelId,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        self.close.notify(&self.app, &self.session_id);
        Ok(())
    }

    // The connection itself ended: network drop, keepalive timeout, a disconnect from either
    // side. russh reports this here, not as a channel close.
    async fn disconnected(
        &mut self,
        reason: DisconnectReason<Self::Error>,
    ) -> Result<(), Self::Error> {
        self.close.notify(&self.app, &self.session_id);
        match reason {
            // an error has to be returned again for the session's join handle to see it too
            DisconnectReason::ReceivedDisconnect(_) => Ok(()),
            DisconnectReason::Error(e) => Err(e),
        }
    }
}

struct SshSession {
    handle: Arc<Handle<ForwardingHandler>>,
    write: Arc<ChannelWriteHalf<client::Msg>>,
}

#[derive(Default)]
struct SshSessions(AsyncMutex<HashMap<String, SshSession>>);

/// Arguments of `ssh_connect`, sent by the webview as a single `args` object.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectArgs {
    session_id: String,
    host: String,
    port: u16,
    username: String,
    password: String,
    /// Size of the terminal that is already rendered, so the shell starts on the right grid.
    cols: u32,
    rows: u32,
}

fn known_hosts_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("SSH_CONNECT_FAILED: cannot resolve app data dir: {e}"))?;
    Ok(dir.join("known_hosts"))
}

/// Waits for the server's answer to a channel request that asked for one.
async fn expect_reply(read_half: &mut ChannelReadHalf, request: &str) -> Result<(), String> {
    loop {
        match read_half.wait().await {
            Some(ChannelMsg::Success) => return Ok(()),
            Some(ChannelMsg::Failure) => return Err(format!("REQUEST_DENIED: {request}")),
            // window adjustments and early output need no answer here
            Some(_) => continue,
            None => {
                return Err(format!(
                    "SSH_CONNECT_FAILED: channel closed before the {request} reply"
                ))
            }
        }
    }
}

#[tauri::command]
async fn ssh_connect(
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    args: ConnectArgs,
    on_event: Channel<String>,
) -> Result<(), String> {
    let ConnectArgs {
        session_id,
        host,
        port,
        username,
        password,
        cols,
        rows,
    } = args;
    let known_hosts = known_hosts_path(&app)?;
    let config = Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        keepalive_max: KEEPALIVE_MAX,
        // keystrokes must not wait in Nagle's small-packet queue
        nodelay: true,
        ..Default::default()
    });
    let handler = ForwardingHandler {
        session_id: session_id.clone(),
        host: host.clone(),
        port,
        known_hosts: known_hosts.clone(),
        on_event,
        app: app.clone(),
        host_key_rejected: Arc::new(AtomicBool::new(false)),
        close: CloseSignal::default(),
    };
    let key_rejected = handler.host_key_rejected.clone();
    let close = handler.close.clone();

    let connect = async {
        let mut handle = client::connect(config, (host.clone(), port), handler)
            .await
            .map_err(|e| {
                if key_rejected.load(Ordering::SeqCst) {
                    // the webview turns this code plus path into a localized message
                    format!("HOST_KEY_CHANGED: {}", known_hosts.display())
                } else {
                    format!("SSH_CONNECT_FAILED: {e}")
                }
            })?;

        let authenticated = handle
            .authenticate_password(username, password)
            .await
            .map_err(|e| format!("SSH_CONNECT_FAILED: {e}"))?;
        if !authenticated.success() {
            return Err("AUTH_FAILED: authorization failed".to_string());
        }

        let channel = handle
            .channel_open_session()
            .await
            .map_err(|e| format!("SSH_CONNECT_FAILED: {e}"))?;
        let (mut read_half, write) = channel.split();

        write
            .request_pty(true, "xterm-256color", cols, rows, 0, 0, &[])
            .await
            .map_err(|e| format!("SSH_CONNECT_FAILED: {e}"))?;
        expect_reply(&mut read_half, "pty").await?;

        write
            .request_shell(true)
            .await
            .map_err(|e| format!("SSH_CONNECT_FAILED: {e}"))?;
        expect_reply(&mut read_half, "shell").await?;
        // output is streamed through Handler::data, so the read half has no consumer
        drop(read_half);

        // from here on the tab owns the session and has to hear when it ends
        close.set_live();
        if handle.is_closed() {
            // it ended before going live, so the handler skipped the notice
            close.notify(&app, &session_id);
        }
        Ok(SshSession {
            handle: Arc::new(handle),
            write: Arc::new(write),
        })
    };

    // one `?` for the timeout, one for the connect result
    let session = tokio::time::timeout(CONNECT_TIMEOUT, connect)
        .await
        .map_err(|_| format!("SSH_CONNECT_TIMEOUT: {host}:{port}"))??;

    sessions.0.lock().await.insert(session_id, session);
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
