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

mod account;
mod agent;
mod agent_provider;
mod device_identity;
#[cfg(test)]
mod forwarding_tests;
mod hosts;
mod mcp_bridge;
mod mcp_stdio;
mod monitoring;
mod otp;
mod port_forwarding;
mod screen_lock;
mod secrets;
mod ssh;
mod ssh_auth;
mod storage;
mod terminal_context;
mod updates;
use tauri::{ipc::Channel, AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex as AsyncMutex;

/// Deadline for SSH transport, and separately for PTY and shell setup.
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
    routes: ssh::forwarding::RemoteRoutes,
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
        static KNOWN_HOSTS_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = KNOWN_HOSTS_LOCK.lock().unwrap();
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

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: russh::Channel<client::Msg>,
        address: &str,
        port: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: client::ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        if self.routes.dispatch(address, port, channel) {
            reply.accept().await;
        }
        Ok(())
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
    forwarding: Arc<port_forwarding::SessionTunnels>,
    connection_id: String,
    host_identity: hosts::HostIdentity,
    output: terminal_context::Output,
    handle: Arc<Handle<ForwardingHandler>>,
    write: Arc<ChannelWriteHalf<client::Msg>>,
}

#[derive(Default)]
struct SshSessions(AsyncMutex<HashMap<String, SshSession>>);

impl SshSessions {
    async fn output(
        &self,
        connection_id: &str,
        session_id: &str,
    ) -> Result<terminal_context::Output, String> {
        self.0
            .lock()
            .await
            .get(session_id)
            .filter(|session| session.connection_id == connection_id)
            .map(|session| session.output.clone())
            .ok_or_else(|| "SSH_SESSION_NOT_FOUND".into())
    }
}

#[cfg(test)]
struct AuthArgs {
    host: String,
    port: u16,
    username: String,
}

/// Arguments of `ssh_connect`, sent by the webview as a single `args` object.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConnectArgs {
    session_id: String,
    connection_id: String,
    cols: u32,
    rows: u32,
}

fn emit_terminal_data(on_event: &Channel<String>, output: &terminal_context::Output, data: &[u8]) {
    output.append(data);
    let _ = on_event.send(base64::engine::general_purpose::STANDARD.encode(data));
}

/// Waits for a PTY or shell reply and preserves data sent before the reply.
async fn expect_reply(
    read_half: &mut ChannelReadHalf,
    request: &str,
    on_event: &Channel<String>,
    output: &terminal_context::Output,
) -> Result<(), String> {
    loop {
        match read_half.wait().await {
            Some(ChannelMsg::Success) => return Ok(()),
            Some(ChannelMsg::Failure) => return Err(format!("REQUEST_DENIED: {request}")),
            Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                emit_terminal_data(on_event, output, &data);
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

#[cfg(test)]
async fn connect_transport(
    known_hosts: PathBuf,
    host: &str,
    port: u16,
    close: Option<ShellClose>,
) -> Result<Handle<ForwardingHandler>, String> {
    connect_hop(known_hosts, host, port, close, Default::default(), None).await
}

async fn connect_hop(
    known_hosts: PathBuf,
    host: &str,
    port: u16,
    close: Option<ShellClose>,
    routes: ssh::forwarding::RemoteRoutes,
    via: Option<&Handle<ForwardingHandler>>,
) -> Result<Handle<ForwardingHandler>, String> {
    let config = Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        keepalive_max: KEEPALIVE_MAX,
        nodelay: true,
        ..Default::default()
    });
    let key_rejected = Arc::new(AtomicBool::new(false));
    let handler = ForwardingHandler {
        host: host.to_owned(),
        port,
        known_hosts: known_hosts.clone(),
        host_key_rejected: key_rejected.clone(),
        close,
        routes,
    };
    let target = format!("{host}:{port}");
    let connect = async {
        if let Some(previous) = via {
            let channel = ssh::forwarding::direct_channel(
                previous,
                host,
                port,
                ssh::forwarding::local_origin(),
            )
            .await?;
            client::connect_stream(config, channel.into_stream(), handler).await
        } else {
            client::connect(config, (host, port), handler).await
        }
    };
    tokio::time::timeout(CONNECT_TIMEOUT, connect)
        .await
        .map_err(|_| format!("SSH_CONNECT_TIMEOUT: {target}"))?
        .map_err(|error| {
            if key_rejected.load(Ordering::SeqCst) {
                format!("HOST_KEY_CHANGED: {target} ({})", known_hosts.display())
            } else {
                format!("SSH_CONNECT_FAILED: {target}: {error}")
            }
        })
}

#[cfg(test)]
async fn connect_authenticated(
    known_hosts: PathBuf,
    args: AuthArgs,
    close: Option<ShellClose>,
    password: impl std::future::Future<Output = Result<zeroize::Zeroizing<String>, String>>,
) -> Result<Handle<ForwardingHandler>, String> {
    let mut handle = connect_transport(known_hosts, &args.host, args.port, close).await?;
    ssh_auth::password(&mut handle, &args.username, password.await?).await?;
    Ok(handle)
}

struct ConnectedHost {
    identity: hosts::HostIdentity,
    username: String,
    handle: Handle<ForwardingHandler>,
    jumps: Vec<Handle<ForwardingHandler>>,
}

async fn disconnect_path(handle: &Handle<ForwardingHandler>, jumps: &[Handle<ForwardingHandler>]) {
    for connection in std::iter::once(handle).chain(jumps.iter().rev()) {
        let _ = connection
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
    }
}

async fn connect_host(
    app: AppHandle,
    hops: Vec<hosts::HostCredentials>,
    close: Option<ShellClose>,
    routes: ssh::forwarding::RemoteRoutes,
    on_auth: Channel<ssh_auth::Challenge>,
) -> Result<ConnectedHost, String> {
    if hops.len() > 1 {
        account::require(&app).await?;
    }
    let mut jumps = Vec::new();
    let mut hops = hops.into_iter().peekable();
    let known_hosts = storage::known_hosts_path(&app)?;
    let connection = async {
        while let Some((identity, credentials)) = hops.next() {
            let final_hop = hops.peek().is_none();
            let target = identity.target();
            let mut handle = connect_hop(
                known_hosts.clone(),
                &target.host,
                target.port,
                if final_hop { close.clone() } else { None },
                if final_hop {
                    routes.clone()
                } else {
                    Default::default()
                },
                jumps.last(),
            )
            .await?;
            let username = credentials.username.clone();
            let label = identity.label();
            let auth = ssh_auth::authenticate(
                app.clone(),
                &mut handle,
                target,
                &label,
                credentials,
                on_auth.clone(),
            )
            .await;
            if let Err(error) = auth {
                let _ = handle
                    .disconnect(russh::Disconnect::ByApplication, "", "en")
                    .await;
                return Err(if final_hop {
                    error
                } else {
                    format!("SSH_JUMP_AUTH_FAILED: {label} | {error}")
                });
            }
            if final_hop {
                return Ok((identity, username, handle));
            }
            jumps.push(handle);
        }
        Err("SSH_HOST_NOT_FOUND".into())
    }
    .await;
    match connection {
        Ok((identity, username, handle)) => Ok(ConnectedHost {
            identity,
            username,
            handle,
            jumps,
        }),
        Err(error) => {
            if let Some((last, previous)) = jumps.split_last() {
                disconnect_path(last, previous).await;
            }
            Err(error)
        }
    }
}

#[tauri::command]
async fn ssh_test_connection(
    app: AppHandle,
    args: hosts::HostTarget,
    connection_id: Option<String>,
    on_auth: Channel<ssh_auth::Challenge>,
) -> Result<(), String> {
    let hops = hosts::authentication(&app, connection_id, args.normalized()).await?;
    let connection = connect_host(app, hops, None, Default::default(), on_auth).await?;
    disconnect_path(&connection.handle, &connection.jumps).await;
    Ok(())
}

#[tauri::command]
async fn ssh_connect(
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    args: ConnectArgs,
    on_event: Channel<String>,
    on_auth: Channel<ssh_auth::Challenge>,
) -> Result<String, String> {
    let ConnectArgs {
        session_id,
        connection_id,
        cols,
        rows,
    } = args;
    let hops = hosts::saved_session(&app, connection_id.clone()).await?;
    let close = ShellClose {
        app: app.clone(),
        session_id: session_id.clone(),
        signal: CloseSignal::default(),
    };
    let forwarding = Arc::new(port_forwarding::SessionTunnels::default());
    let ConnectedHost {
        identity: host_identity,
        username,
        handle,
        jumps,
    } = connect_host(
        app.clone(),
        hops,
        Some(close.clone()),
        forwarding.routes.clone(),
        on_auth,
    )
    .await?;
    let target = host_identity.label();
    let output = terminal_context::Output::default();
    let setup = async {
        let channel = handle
            .channel_open_session()
            .await
            .map_err(|error| format!("SSH_CONNECT_FAILED: {error}"))?;
        let (mut read, write) = channel.split();
        write
            .request_pty(true, "xterm-256color", cols, rows, 0, 0, &[])
            .await
            .map_err(|error| format!("SSH_CONNECT_FAILED: {error}"))?;
        expect_reply(&mut read, "pty", &on_event, &output).await?;
        write
            .request_shell(true)
            .await
            .map_err(|error| format!("SSH_CONNECT_FAILED: {error}"))?;
        expect_reply(&mut read, "shell", &on_event, &output).await?;
        Ok::<_, String>((read, write))
    };
    let setup = tokio::time::timeout(CONNECT_TIMEOUT, setup)
        .await
        .map_err(|_| format!("SSH_CONNECT_TIMEOUT: {target}"))
        .and_then(|result| result);
    let (mut read, write) = match setup {
        Ok(channels) => channels,
        Err(error) => {
            disconnect_path(&handle, &jumps).await;
            return Err(error);
        }
    };

    let handle = Arc::new(handle);
    storage::record_connection(app.clone(), connection_id.clone());
    sessions.0.lock().await.insert(
        session_id.clone(),
        SshSession {
            forwarding: forwarding.clone(),
            connection_id: connection_id.clone(),
            host_identity,
            output: output.clone(),
            handle: handle.clone(),
            write: Arc::new(write),
        },
    );
    close.signal.set_live();
    port_forwarding::restore(
        app,
        connection_id,
        session_id,
        handle.clone(),
        forwarding.clone(),
    );
    // Read the PTY channel only. Exec-channel output belongs to its own consumer.
    tauri::async_runtime::spawn(async move {
        while let Some(message) = read.wait().await {
            match message {
                ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                    emit_terminal_data(&on_event, &output, &data);
                }
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        forwarding.shutdown();
        close.notify();
        disconnect_path(&handle, &jumps).await;
    });
    Ok(username)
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
    app: AppHandle,
    sessions: State<'_, SshSessions>,
    runtime: State<'_, agent::Runtime>,
    session_id: String,
) -> Result<(), String> {
    let session = sessions.0.lock().await.remove(&session_id);
    runtime.cancel(&session_id);
    mcp_bridge::remove_session(&app, &session_id);
    if let Some(session) = session {
        session.forwarding.shutdown();
        let _ = session
            .handle
            .disconnect(russh::Disconnect::ByApplication, "", "en")
            .await;
    }
    Ok(())
}

fn main() {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "mcp-serve")
    {
        if let Err(error) = tauri::async_runtime::block_on(mcp_stdio::serve()) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    data_studio_agent::capabilities::registry::init_registry(&[agent::register]);
    let builder = tauri::Builder::default();
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_focus();
        }
    }));
    builder
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(updates::diagnostic_logger())
        .plugin(tauri_plugin_deep_link::init())
        .manage(storage::Runtime::default())
        .manage(SshSessions::default())
        .manage(port_forwarding::RuleChanges::default())
        .manage(ssh_auth::Pending::default())
        .manage(account::Runtime::default())
        .manage(agent::Runtime::default())
        .manage(mcp_bridge::Runtime::default())
        .manage(terminal_context::CommandPolicy::default())
        .setup(|app| {
            storage::start(app.handle().clone());
            account::listen(app.handle());
            if terminal_context::CommandPolicy::restore(app.handle()).is_err() {
                log::error!("Could not load custom AnyTerm command rules");
            }
            mcp_bridge::restore(app.handle().clone());
            #[cfg(debug_assertions)] // only include this code on debug builds
            {
                let window = app.get_webview_window("main").unwrap();
                window.open_devtools();
                window.close_devtools();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            storage::vault_status,
            storage::vault_unlock,
            storage::vault_lock,
            storage::vault_change_mode,
            storage::vault_retry_keychain_cleanup,
            storage::list_hosts,
            storage::save_host,
            storage::remove_host,
            storage::list_keychains,
            storage::save_keychain,
            storage::remove_keychain,
            port_forwarding::list_forwarding_rules,
            port_forwarding::save_forwarding_rule,
            port_forwarding::remove_forwarding_rule,
            port_forwarding::set_forwarding_running,
            ssh_connect,
            ssh_test_connection,
            ssh_auth::ssh_auth_answer,
            ssh_auth::ssh_agent_identities,
            ssh_auth::ssh_pick_key_file,
            monitoring::ssh_sample_resources,
            ssh_write,
            ssh_resize,
            ssh_disconnect,
            updates::check_app_update,
            updates::install_app_update,
            account::get_anyterm_account,
            account::start_anyterm_sign_in,
            account::sign_out_anyterm,
            agent::assistant_terminal_excerpt,
            agent::run_agent_loop,
            agent::cancel_agent_loop,
            agent::get_agent_context_usage,
            agent::compact_agent_session,
            agent::validate_assistant_suggestion,
            agent_provider::get_assistant_provider,
            agent_provider::save_assistant_provider,
            agent_provider::clear_assistant_provider,
            terminal_context::get_assistant_command_rules,
            terminal_context::save_assistant_command_rules,
            mcp_bridge::get_mcp_state,
            mcp_bridge::save_mcp_access,
            mcp_bridge::share_mcp_terminal,
            mcp_bridge::resolve_mcp_request,
            mcp_bridge::get_mcp_audit
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                mcp_bridge::stop(app);
            }
        });
}
