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

mod monitoring;
mod updates;
use tauri::{ipc::Channel, AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex as AsyncMutex;

/// Upper bound for the whole connect sequence: TCP, key exchange, auth and shell setup.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Probe an idle connection at this interval and drop it after `KEEPALIVE_MAX` missed probes.
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const KEEPALIVE_MAX: usize = 3;

/// Everything needed to route SSH stream events for one tab.
struct ForwardingHandler {
    host: String,
    port: u16,
    known_hosts: PathBuf,

    host_key_rejected: Arc<AtomicBool>,
    close: Option<ShellClose>,
}

#[derive(Clone)]
struct ShellClose {
    app: AppHandle,
    session_id: String,
    signal: CloseSignal,
}

impl ShellClose {
    fn notify(&self) {
        self.signal.notify(&self.app, &self.session_id);
    }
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

    // The connection itself ended: network drop, keepalive timeout, a disconnect from either
    // side. russh reports this here, not as a channel close.
    async fn disconnected(
        &mut self,
        reason: DisconnectReason<Self::Error>,
    ) -> Result<(), Self::Error> {
        if let Some(close) = &self.close {
            close.notify();
        }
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

#[derive(serde::Deserialize)]
struct AuthArgs {
    host: String,
    port: u16,
    username: String,
    password: String,
}

/// Arguments of `ssh_connect`, sent by the webview as a single `args` object.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectArgs {
    session_id: String,
    #[serde(flatten)]
    authentication: AuthArgs,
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

fn emit_terminal_data(on_event: &Channel<String>, data: &[u8]) {
    let _ = on_event.send(base64::engine::general_purpose::STANDARD.encode(data));
}

/// Waits for a PTY or shell reply and preserves data sent before the reply.
async fn expect_reply(
    read_half: &mut ChannelReadHalf,
    request: &str,
    on_event: &Channel<String>,
) -> Result<(), String> {
    loop {
        match read_half.wait().await {
            Some(ChannelMsg::Success) => return Ok(()),
            Some(ChannelMsg::Failure) => return Err(format!("REQUEST_DENIED: {request}")),
            Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                emit_terminal_data(on_event, &data);
            }
            Some(ChannelMsg::Close) | None => {
                return Err(format!(
                    "SSH_CONNECT_FAILED: channel closed before the {request} reply"
                ))
            }
            _ => {}
        }
    }
}

async fn connect_authenticated(
    known_hosts: PathBuf,
    args: AuthArgs,
    close: Option<ShellClose>,
) -> Result<Handle<ForwardingHandler>, String> {
    let AuthArgs {
        host,
        port,
        username,
        password,
    } = args;
    let config = Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        keepalive_max: KEEPALIVE_MAX,
        nodelay: true,
        ..Default::default()
    });
    let key_rejected = Arc::new(AtomicBool::new(false));
    let handler = ForwardingHandler {
        host: host.clone(),
        port,
        known_hosts: known_hosts.clone(),
        host_key_rejected: key_rejected.clone(),
        close,
    };
    let mut handle = client::connect(config, (host, port), handler)
        .await
        .map_err(|error| {
            if key_rejected.load(Ordering::SeqCst) {
                format!("HOST_KEY_CHANGED: {}", known_hosts.display())
            } else {
                format!("SSH_CONNECT_FAILED: {error}")
            }
        })?;
    let authenticated = handle
        .authenticate_password(username, password)
        .await
        .map_err(|error| format!("SSH_CONNECT_FAILED: {error}"))?;
    if !authenticated.success() {
        return Err("AUTH_FAILED: authorization failed".to_string());
    }
    Ok(handle)
}

#[tauri::command]
async fn ssh_test_connection(app: AppHandle, args: AuthArgs) -> Result<(), String> {
    let target = format!("{}:{}", args.host, args.port);
    let handle = tokio::time::timeout(
        CONNECT_TIMEOUT,
        connect_authenticated(known_hosts_path(&app)?, args, None),
    )
    .await
    .map_err(|_| format!("SSH_CONNECT_TIMEOUT: {target}"))??;
    let _ = handle
        .disconnect(russh::Disconnect::ByApplication, "", "en")
        .await;
    Ok(())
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
        authentication,
        cols,
        rows,
    } = args;
    let target = format!("{}:{}", authentication.host, authentication.port);
    let close = ShellClose {
        app: app.clone(),
        session_id: session_id.clone(),
        signal: CloseSignal::default(),
    };
    let known_hosts = known_hosts_path(&app)?;
    let setup = async {
        let handle =
            connect_authenticated(known_hosts, authentication, Some(close.clone())).await?;
        let channel = handle
            .channel_open_session()
            .await
            .map_err(|error| format!("SSH_CONNECT_FAILED: {error}"))?;
        let (mut read, write) = channel.split();
        write
            .request_pty(true, "xterm-256color", cols, rows, 0, 0, &[])
            .await
            .map_err(|error| format!("SSH_CONNECT_FAILED: {error}"))?;
        expect_reply(&mut read, "pty", &on_event).await?;
        write
            .request_shell(true)
            .await
            .map_err(|error| format!("SSH_CONNECT_FAILED: {error}"))?;
        expect_reply(&mut read, "shell", &on_event).await?;
        Ok::<_, String>((handle, read, write))
    };
    let (handle, mut read, write) = tokio::time::timeout(CONNECT_TIMEOUT, setup)
        .await
        .map_err(|_| format!("SSH_CONNECT_TIMEOUT: {target}"))??;

    sessions.0.lock().await.insert(
        session_id,
        SshSession {
            handle: Arc::new(handle),
            write: Arc::new(write),
        },
    );
    close.signal.set_live();
    // Read the PTY channel only. Exec-channel output belongs to its own consumer.
    tauri::async_runtime::spawn(async move {
        while let Some(message) = read.wait().await {
            match message {
                ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                    emit_terminal_data(&on_event, &data);
                }
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        close.notify();
    });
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
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(updates::diagnostic_logger())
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
            ssh_test_connection,
            monitoring::ssh_sample_resources,
            ssh_write,
            ssh_resize,
            ssh_disconnect,
            updates::check_app_update,
            updates::install_app_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
