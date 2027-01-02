use base64::Engine;
use data_studio_agent::net::{
    auth::AuthProvider,
    known_hosts::KnownHosts,
    route::{plan_route, Endpoint, FeatureSet, HostPort, ProxyHop, Route},
    russh,
    ssh::{SshChain, SshHandler as ForwardingHandler},
    NetError,
};
use russh::client::{self, Handle};
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
use std::collections::HashMap;
#[cfg(test)]
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

#[cfg(any(desktop, target_env = "ohos"))]
mod account;
#[cfg(all(mobile, not(target_env = "ohos")))]
#[path = "mobile_account.rs"]
mod account;
mod agent;
mod agent_provider;
mod ai_permissions;
mod desktop;
#[cfg(any(desktop, target_env = "ohos"))]
mod device_identity;
mod host_system;
mod host_transfer;
mod hosts;
mod jobs;
#[cfg(any(desktop, target_env = "ohos"))]
mod local_terminal;
mod mcp_bridge;
#[cfg(desktop)]
mod mcp_stdio;
#[cfg(all(test, desktop))]
#[path = "mobile_account/state.rs"]
mod mobile_account_state;
#[cfg(mobile)]
mod mobile_files;
#[cfg(any(mobile, test))]
mod mobile_trust;
mod monitoring;
#[cfg(target_env = "ohos")]
mod ohos;
#[cfg(any(test, target_env = "ohos"))]
mod ohos_bridge;
mod otp;
mod port_forwarding;
mod screen_lock;
mod secrets;
mod sftp;
mod shell_integration;
mod ssh_auth;
mod storage;
mod tasks;
#[cfg(target_env = "ohos")]
use ohos as terminal_clipboard;
#[cfg(all(mobile, not(target_env = "ohos")))]
#[path = "mobile_clipboard.rs"]
mod terminal_clipboard;
#[cfg(desktop)]
mod terminal_clipboard;
mod terminal_context;
mod terminal_files;
mod terminal_recording;
mod terminal_schemes;
#[cfg(desktop)]
mod updates;
use tauri::{ipc::Channel, AppHandle, Emitter, Manager, State};
use tokio::sync::Mutex as AsyncMutex;

/// Deadline for SSH transport, and separately for PTY and shell setup.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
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

struct SshSession {
    connection_id: String,
    host_identity: hosts::HostIdentity,
    proxy_enabled: bool,
    output: terminal_context::Output,
    recorder: Arc<terminal_recording::Recorder>,
    handle: Arc<Handle<ForwardingHandler>>,
    write: Arc<ChannelWriteHalf<client::Msg>>,
    files: Option<Arc<sftp::Transport>>,
    transferring: Arc<AtomicBool>,
}

#[derive(Default)]
struct SshSessions(AsyncMutex<HashMap<String, SshSession>>);

impl SshSessions {
    async fn recorder(&self, session_id: &str) -> Option<Arc<terminal_recording::Recorder>> {
        self.0
            .lock()
            .await
            .get(session_id)
            .map(|session| session.recorder.clone())
    }

    async fn output(
        &self,
        connection_id: &str,
        identity: &crate::hosts::HostIdentity,
        session_id: &str,
    ) -> Result<terminal_context::Output, String> {
        self.0
            .lock()
            .await
            .get(session_id)
            .filter(|session| {
                session.connection_id == connection_id && &session.host_identity == identity
            })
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
    tmux: Option<shell_integration::Multiplexer>,
    integration: Option<shell_integration::Shell>,
    #[serde(default)]
    auto_integration: bool,
    identity_nonce: Option<String>,
    session_id: String,
    #[serde(default)]
    connection_id: String,
    #[serde(default)]
    quick_target: Option<hosts::HostTarget>,
    expected_revisions: Option<Vec<i64>>,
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

fn endpoint(host: &str, port: u16, username: String, method: &str) -> Endpoint {
    Endpoint {
        address: HostPort::new(host, port),
        username,
        auth_method: method.to_owned(),
        auth_scope: Default::default(),
        timeout: CONNECT_TIMEOUT,
        keepalive: Duration::from_secs(30),
        verify_host_key: true,
    }
}

#[cfg(test)]
async fn connect_transport(
    known_hosts: PathBuf,
    host: &str,
    port: u16,
    close: Option<ShellClose>,
) -> Result<Handle<ForwardingHandler>, String> {
    data_studio_agent::net::ssh::connect_hop(
        &endpoint(host, port, String::new(), ""),
        &data_studio_agent::net::dial::Direct,
        Arc::new(KnownHosts::new(known_hosts)),
        Default::default(),
        close.map(|close| Arc::new(move || close.notify()) as _),
    )
    .await
    .map_err(|e| e.to_string())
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

struct HostAuth {
    #[cfg(mobile)]
    trust: Arc<mobile_trust::Trust>,
    app: AppHandle,
    hops: Vec<hosts::HostCredentials>,
    on_auth: Channel<ssh_auth::Challenge>,
}

#[async_trait::async_trait]
impl AuthProvider for HostAuth {
    async fn authenticate(
        &self,
        index: usize,
        _endpoint: &Endpoint,
        handle: &mut Handle<ForwardingHandler>,
    ) -> Result<(), NetError> {
        #[cfg(mobile)]
        self.trust
            .confirm(&_endpoint.address, |fingerprint| {
                ssh_auth::confirm_host(
                    &self.app,
                    _endpoint.address.to_string(),
                    fingerprint,
                    &self.on_auth,
                )
            })
            .await?;
        let (identity, credentials) = &self.hops[index];
        ssh_auth::authenticate(
            self.app.clone(),
            handle,
            identity.target(),
            &identity.label(),
            credentials.clone(),
            self.on_auth.clone(),
        )
        .await
        .map_err(NetError::Authentication)
    }
}

struct ConnectedHost {
    identity: hosts::HostIdentity,
    username: String,
    chain: Arc<SshChain>,
    proxy_enabled: bool,
}

async fn connect_host(
    app: AppHandle,
    hops: Vec<hosts::HostCredentials>,
    close: Option<ShellClose>,
    on_auth: Channel<ssh_auth::Challenge>,
) -> Result<ConnectedHost, String> {
    let (target, credentials) = hops.last().ok_or("SSH_HOST_NOT_FOUND")?;
    let username = credentials.username.clone();
    let known_hosts = storage::known_hosts_path(&app)?;
    let proxy = target.target().use_system_proxy.then_some(ProxyHop::System);
    let to_endpoint = |(identity, credentials): &hosts::HostCredentials| {
        let target = identity.target();
        let mut endpoint = endpoint(
            &target.host,
            target.port,
            credentials.username.clone(),
            target.auth_method.name(),
        );
        if let Some(seconds) = target.keepalive_seconds {
            endpoint.keepalive = Duration::from_secs(u64::from(seconds));
        }
        endpoint
    };
    let jump_route = Route {
        proxy,
        hops: hops[..hops.len() - 1].iter().map(to_endpoint).collect(),
    };
    let plan = plan_route(jump_route, FeatureSet::ALL);
    let mut route = plan.active;
    let proxy_enabled = route.proxy.is_some();
    route
        .hops
        .push(to_endpoint(hops.last().expect("target endpoint")));
    #[cfg(mobile)]
    let verifier = Arc::new(mobile_trust::Trust::new(known_hosts));
    #[cfg(desktop)]
    let verifier = Arc::new(KnownHosts::new(known_hosts));
    let mut auth = HostAuth {
        app,
        hops,
        on_auth,
        #[cfg(mobile)]
        trust: verifier.clone(),
    };
    let chain = SshChain::connect(
        &route,
        verifier,
        &auth,
        close.map(|close| Arc::new(move || close.notify()) as _),
    )
    .await
    .map_err(|error| match error {
        NetError::Hop { source, .. } if route.hops.len() == 1 => source.to_string(),
        error => error.to_string(),
    })?;
    let (identity, _) = auth.hops.pop().expect("target endpoint");
    Ok(ConnectedHost {
        identity,
        username,
        chain: Arc::new(chain),
        proxy_enabled,
    })
}

#[tauri::command]
async fn ssh_host_fingerprint(
    app: AppHandle,
    host: String,
    port: u16,
) -> Result<Option<String>, String> {
    KnownHosts::new(storage::known_hosts_path(&app)?)
        .fingerprint(&HostPort::new(host, port))
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn unpin_ssh_host(app: AppHandle, host: String, port: u16) -> Result<(), String> {
    KnownHosts::new(storage::known_hosts_path(&app)?)
        .unpin(&HostPort::new(host, port))
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn ssh_test_connection(
    app: AppHandle,
    args: hosts::HostTarget,
    connection_id: Option<String>,
    on_auth: Channel<ssh_auth::Challenge>,
) -> Result<Option<String>, String> {
    let hops = hosts::authentication(&app, connection_id.clone(), args.normalized()).await?;
    let connection = connect_host(app.clone(), hops, None, on_auth).await?;
    let system = host_system::detect(&connection.chain.session()).await;
    connection.chain.disconnect().await;
    if let (Some(id), Some(name)) = (connection_id, system.as_ref()) {
        host_system::Target::ssh(id, connection.identity.target())
            .record(app, name.clone())
            .await;
    }
    Ok(system)
}

fn saved_ssh_target(quick: bool, id: &str) -> Result<bool, String> {
    if quick != id.is_empty() {
        return Err("SSH_HOST_INVALID".into());
    }
    Ok(!quick)
}

#[test]
fn quick_connections_cannot_claim_saved_resources() {
    assert!(saved_ssh_target(true, "saved").is_err());
    assert!(saved_ssh_target(false, "").is_err());
    assert_eq!(saved_ssh_target(true, ""), Ok(false));
    assert_eq!(saved_ssh_target(false, "saved"), Ok(true));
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
        tmux,
        integration,
        auto_integration,
        identity_nonce,
        session_id,
        connection_id,
        quick_target,
        expected_revisions,
        cols,
        rows,
    } = args;
    let saved = saved_ssh_target(quick_target.is_some(), &connection_id)?;
    let hops = if let Some(target) = quick_target {
        hosts::authentication(&app, None, target.normalized()).await?
    } else {
        hosts::saved_session(&app, connection_id.clone(), expected_revisions).await?
    };
    let close = ShellClose {
        app: app.clone(),
        session_id: session_id.clone(),
        signal: CloseSignal::default(),
    };
    let ConnectedHost {
        identity: host_identity,
        username,
        chain,
        proxy_enabled,
    } = connect_host(app.clone(), hops, Some(close.clone()), on_auth).await?;
    let handle = chain.session();
    let target = host_identity.label();
    let output = terminal_context::Output::default();
    let setup = async {
        let automatic = auto_integration && tmux.is_none() && integration.is_none();
        let integration = if automatic {
            shell_integration::detect(&handle).await
        } else {
            integration
        };
        let command = if let Some(target) = tmux {
            Some(shell_integration::attach(&handle, &target).await?)
        } else {
            integration.map(|shell| {
                shell_integration::launch(
                    shell,
                    identity_nonce
                        .as_deref()
                        .and_then(|n| uuid::Uuid::parse_str(n).ok())
                        .unwrap_or_else(uuid::Uuid::new_v4),
                    automatic,
                )
            })
        };
        let open_pty = || async {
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
            Ok::<_, String>((read, write))
        };
        let (mut read, mut write) = open_pty().await?;
        if let Some(command) = command {
            write
                .exec(true, command)
                .await
                .map_err(|error| format!("SSH_CONNECT_FAILED: {error}"))?;
            match expect_reply(&mut read, "shell", &on_event, &output).await {
                Ok(()) => return Ok((read, write)),
                Err(error) if !automatic => return Err(error),
                Err(_) => {
                    // Some servers allow probes but deny PTY exec. Fall back
                    // on a fresh channel without repeating authentication.
                    let _ = write.close().await;
                    (read, write) = open_pty().await?;
                }
            }
        }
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
            chain.disconnect().await;
            return Err(error);
        }
    };

    let system_target =
        saved.then(|| host_system::Target::ssh(connection_id.clone(), host_identity.target()));
    let recorder = Arc::new(terminal_recording::Recorder::default());
    let transferring = Arc::new(AtomicBool::new(false));
    {
        let state = app.state::<port_forwarding::RuleChanges>();
        let mut forwards = state.0.lock().await;
        let mut sessions = sessions.0.lock().await;
        if sessions.contains_key(&session_id) {
            chain.disconnect().await;
            return Err("SSH_SESSION_ALREADY_CONNECTED".into());
        }
        sessions.insert(
            session_id.clone(),
            SshSession {
                connection_id: connection_id.clone(),
                host_identity,
                proxy_enabled,
                output: output.clone(),
                recorder: recorder.clone(),
                handle: handle.clone(),
                write: Arc::new(write),
                files: Some(Arc::new(sftp::Transport(chain.clone()))),
                transferring: transferring.clone(),
            },
        );
        if saved {
            port_forwarding::register(&mut forwards, &connection_id, session_id.clone(), chain);
        }
    }
    close.signal.set_live();
    if let Some(target) = system_target {
        let system_app = app.clone();
        let system_handle = handle.clone();
        tauri::async_runtime::spawn(async move {
            if let Some(name) = host_system::detect(&system_handle).await {
                target.record(system_app, name).await;
            }
        });
    }
    if saved {
        storage::record_connection(app.clone(), connection_id.clone());
        port_forwarding::restore(app.clone(), connection_id, session_id.clone());
    }
    // Read the PTY channel only. Exec-channel output belongs to its own consumer.
    tauri::async_runtime::spawn(async move {
        while let Some(message) = read.wait().await {
            match message {
                ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                    if transferring.load(Ordering::Relaxed) {
                        let _ =
                            on_event.send(base64::engine::general_purpose::STANDARD.encode(&data));
                    } else {
                        emit_terminal_data(&on_event, &output, &data);
                        recorder.output(&app, &session_id, &data);
                    }
                }
                ChannelMsg::ExitStatus { .. } | ChannelMsg::ExitSignal { .. } => {
                    let _ = app.emit("ssh-shell-exited", &session_id);
                }
                ChannelMsg::Close => break,
                _ => {}
            }
        }
        app.state::<desktop::Sessions>()
            .disconnect_by_ssh_session(&session_id);
        recorder.close(&app, &session_id).await;
        app.state::<agent::Runtime>().cancel(&session_id);
        mcp_bridge::remove_session(&app, &session_id);
        app.state::<terminal_files::Runtime>()
            .clear(&session_id)
            .await;
        port_forwarding::detach(&app, &session_id, Some(&handle)).await;
        close.notify();
    });
    Ok(username)
}

#[tauri::command]
async fn ssh_write(
    sessions: State<'_, SshSessions>,
    session_id: String,
    data: String,
    binary: Option<bool>,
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
    let data = if binary.unwrap_or(false) {
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|_| "SSH_INVALID_BINARY_DATA")?
    } else {
        data.into_bytes()
    };
    write
        .data(data.as_slice())
        .await
        .map_err(|e| format!("SSH_WRITE_FAILED: {e}"))
}

#[tauri::command]
async fn ssh_transfer_mode(
    sessions: State<'_, SshSessions>,
    session_id: String,
    active: bool,
) -> Result<(), String> {
    let sessions = sessions.0.lock().await;
    let session = sessions.get(&session_id).ok_or("SSH_SESSION_NOT_FOUND")?;
    session.transferring.store(active, Ordering::Relaxed);
    Ok(())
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

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionDependents {
    tunneled_desktops: Vec<String>,
    running_forwards: usize,
    shared_mcp: bool,
}

#[tauri::command]
async fn ssh_session_dependents(
    app: AppHandle,
    session_id: String,
) -> Result<SessionDependents, String> {
    let tunneled_desktops = app
        .state::<desktop::Sessions>()
        .dependents_of_ssh(&session_id);
    let running_forwards = {
        let state = app.state::<port_forwarding::RuleChanges>();
        let map = state.0.lock().await;
        map.values()
            .map(|host| host.running_count_for_session(&session_id))
            .sum()
    };
    let shared_mcp = mcp_bridge::is_session_shared(&app, &session_id);
    Ok(SessionDependents {
        tunneled_desktops,
        running_forwards,
        shared_mcp,
    })
}

#[tauri::command]
async fn ssh_disconnect(
    app: AppHandle,
    runtime: State<'_, agent::Runtime>,
    session_id: String,
) -> Result<(), String> {
    runtime.cancel(&session_id);
    app.state::<jobs::Jobs>().disconnect_session(&session_id);
    mcp_bridge::remove_session(&app, &session_id);
    app.state::<desktop::Sessions>()
        .disconnect_by_ssh_session(&session_id);
    if let Some(recorder) = app.state::<SshSessions>().recorder(&session_id).await {
        recorder.close(&app, &session_id).await;
    }
    port_forwarding::detach(&app, &session_id, None).await;
    app.state::<terminal_files::Runtime>()
        .clear(&session_id)
        .await;
    Ok(())
}

#[cfg(target_os = "macos")]
const CLOSE_WINDOW_MENU_ID: &str = "close-window";

#[cfg(target_os = "macos")]
fn desktop_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{Menu, MenuItem};

    let menu = Menu::default(app)?;
    // The standard File and Window menu items both claim Command-W before the webview.
    let close = MenuItem::with_id(
        app,
        CLOSE_WINDOW_MENU_ID,
        "Close Window",
        true,
        Some("Cmd+Shift+W"),
    )?;
    for item in menu.items()? {
        let Some(submenu) = item.as_submenu() else {
            continue;
        };
        for (index, item) in submenu.items()?.iter().enumerate() {
            if let Some(predefined) = item.as_predefined_menuitem() {
                // AppKit renders the predefined item as "Close Window". Before the
                // native item exists, muda can still return its mnemonic marker.
                if matches!(
                    predefined.text()?.replace('&', "").as_str(),
                    "Close" | "Close Window"
                ) {
                    submenu.remove(predefined)?;
                    submenu.insert(&close, index)?;
                }
            }
        }
    }
    Ok(menu)
}

#[cfg(target_os = "macos")]
#[tauri::command]
fn use_webview_clipboard_shortcuts(enabled: bool) {
    use objc2::{sel, MainThreadMarker};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let Some(menu) = NSApplication::sharedApplication(main_thread).mainMenu() else {
        return;
    };
    for item in menu.itemArray().iter() {
        if let Some(submenu) = item.submenu() {
            for item in submenu.itemArray().iter() {
                let key = match item.action() {
                    Some(action) if action == sel!(copy:) => "c",
                    Some(action) if action == sel!(paste:) => "v",
                    _ => continue,
                };
                // The Edit menu remains usable by pointer in either focus context.
                item.setKeyEquivalent(&NSString::from_str(if enabled { "" } else { key }));
            }
        }
    }
}

#[cfg(desktop)]
const MIN_WINDOW_SIZE: (f64, f64) = (900.0, 600.0);

#[tauri::command]
fn host_platform() -> &'static str {
    if cfg!(target_env = "ohos") {
        "ohos"
    } else {
        std::env::consts::OS
    }
}

#[cfg(desktop)]
fn clamp_window_to_monitor(window: &tauri::WebviewWindow) {
    let Ok(Some(monitor)) = window.current_monitor() else {
        return;
    };
    let (Ok(size), Ok(position)) = (window.outer_size(), window.outer_position()) else {
        return;
    };
    let factor = monitor.scale_factor();
    let (min_w, min_h) = MIN_WINDOW_SIZE;
    let min_width = (min_w * factor).round() as u32;
    let min_height = (min_h * factor).round() as u32;
    let monitor_origin = monitor.position();
    let monitor_size = monitor.size();

    let width = size.width.max(min_width).min(monitor_size.width);
    let height = size.height.max(min_height).min(monitor_size.height);
    let x = position.x.clamp(
        monitor_origin.x,
        monitor_origin.x + monitor_size.width as i32 - width as i32,
    );
    let y = position.y.clamp(
        monitor_origin.y,
        monitor_origin.y + monitor_size.height as i32 - height as i32,
    );

    if width != size.width || height != size.height {
        let _ = window.set_size(tauri::PhysicalSize::new(width, height));
    }
    if x != position.x || y != position.y {
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(desktop)]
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
    #[cfg(target_env = "ohos")]
    let builder = builder.plugin(ohos::plugin());
    #[cfg(all(desktop, any(target_os = "linux", target_os = "windows")))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.set_focus();
        }
    }));
    #[cfg(target_os = "macos")]
    let builder = builder.menu(desktop_menu).on_menu_event(|app, event| {
        if event.id().as_ref() == CLOSE_WINDOW_MENU_ID {
            if let Some(window) = app
                .webview_windows()
                .into_values()
                .find(|window| window.is_focused().unwrap_or(false))
            {
                let _ = window.close();
            }
        }
    });
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(updates::diagnostic_logger())
        .manage(terminal_clipboard::TerminalClipboard::default());
    #[cfg(any(desktop, target_env = "ohos"))]
    let builder = builder
        .manage(local_terminal::Sessions::default())
        .manage(desktop::Folders::default());
    #[cfg(all(mobile, not(target_env = "ohos")))]
    let builder = builder
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_mobile_account::init())
        .plugin(tauri_plugin_clipboard_manager::init());
    #[cfg(not(target_env = "ohos"))]
    let builder = builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_deep_link::init());
    builder
        .manage(desktop::Sessions::default())
        .manage(account::Runtime::default())
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(storage::Runtime::default())
        .manage(SshSessions::default())
        .manage(monitoring::Runtime::default())
        .manage(sftp::Runtime::default())
        .manage(terminal_files::Runtime::default())
        .manage(port_forwarding::RuleChanges::default())
        .manage(ssh_auth::Pending::default())
        .manage(agent::Runtime::default())
        .manage(jobs::Jobs::default())
        .manage(tasks::Tasks::default())
        .manage(mcp_bridge::Runtime::default())
        .manage(terminal_context::CommandPolicy::default())
        .setup(|app| {
            #[cfg(desktop)]
            account::listen(app.handle());
            #[cfg(all(mobile, not(target_env = "ohos")))]
            account::init(app.handle());
            tasks::restore(app.handle());
            storage::start(app.handle().clone());
            if terminal_context::CommandPolicy::restore(app.handle()).is_err() {
                log::error!("Could not load custom AnyTerm command rules");
            }
            #[cfg(any(desktop, target_env = "ohos"))]
            mcp_bridge::restore(app.handle().clone());
            #[cfg(desktop)]
            if let Some(window) = app.get_webview_window("main") {
                clamp_window_to_monitor(&window);
                #[cfg(not(target_os = "macos"))]
                let _ = window.set_decorations(false);
                let _ = window.show();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            host_platform,
            tasks::agent_activity,
            tasks::control_agent,
            jobs::terminal_jobs,
            jobs::cancel_terminal_job,
            shell_integration::ssh_tmux_sessions,
            shell_integration::redact_terminal_block,
            #[cfg(target_env = "ohos")]
            ohos::request_terminal_notifications,
            #[cfg(target_env = "ohos")]
            ohos::notify_terminal_completion,
            #[cfg(not(target_env = "ohos"))]
            shell_integration::request_terminal_notifications,
            #[cfg(not(target_env = "ohos"))]
            shell_integration::notify_terminal_completion,
            storage::vault_status,
            storage::vault_setup,
            storage::vault_retry_device,
            storage::vault_set_auto_lock,
            storage::vault_files::vault_save_recovery,
            storage::vault_files::vault_recover,
            storage::vault_files::vault_verify_recovery,
            storage::vault_unlock,
            storage::vault_lock,
            storage::vault_change_mode,
            storage::vault_retry_keychain_cleanup,
            storage::list_hosts,
            storage::unified::list_host_records,
            storage::unified::save_host_record,
            storage::unified::remove_host_record,
            storage::unified::preview_host_impact,
            storage::unified::preview_remove_host,
            storage::unified::preview_move_connection,
            storage::unified::move_connection_to_host,
            storage::unified::set_host_favorite,
            storage::unified::list_migration_map,
            desktop::desktop_profiles,
            desktop::save_desktop_profile,
            desktop::remove_desktop_profile,
            desktop::desktop_certificates,
            desktop::remove_desktop_certificate,
            #[cfg(any(desktop, target_env = "ohos"))]
            desktop::desktop_offer,
            #[cfg(any(desktop, target_env = "ohos"))]
            desktop::desktop_pick_folder,
            #[cfg(any(desktop, target_env = "ohos"))]
            desktop::desktop_release_folder,
            #[cfg(desktop)]
            desktop::desktop_read_text,
            desktop::desktop_open,
            desktop::desktop_input,
            desktop::desktop_set_view_only,
            #[cfg(desktop)]
            desktop::desktop_attach_view,
            #[cfg(desktop)]
            desktop::desktop_detach_view,
            #[cfg(desktop)]
            desktop::desktop_open_window,
            #[cfg(desktop)]
            desktop::desktop_update_window_mode,
            #[cfg(desktop)]
            desktop::desktop_return_to_workspace,
            #[cfg(desktop)]
            desktop::desktop_recover_windows,
            desktop::desktop_close,
            ssh_host_fingerprint,
            unpin_ssh_host,
            host_transfer::host_import_sources,
            host_transfer::preview_host_import,
            host_transfer::import_hosts,
            host_transfer::import_host_records,
            host_transfer::export_hosts,
            storage::save_host,
            storage::remove_host,
            storage::list_keychains,
            storage::save_keychain,
            storage::reveal_keychain_password,
            storage::remove_keychain,
            port_forwarding::list_forwarding_rules,
            port_forwarding::save_forwarding_rule,
            port_forwarding::remove_forwarding_rule,
            port_forwarding::set_forwarding_running,
            ssh_connect,
            #[cfg(any(desktop, target_env = "ohos"))]
            local_terminal::list_local_shells,
            #[cfg(any(desktop, target_env = "ohos"))]
            local_terminal::local_open,
            #[cfg(any(desktop, target_env = "ohos"))]
            local_terminal::local_write,
            #[cfg(any(desktop, target_env = "ohos"))]
            local_terminal::local_resize,
            #[cfg(any(desktop, target_env = "ohos"))]
            local_terminal::local_disconnect,
            ssh_test_connection,
            ssh_auth::ssh_auth_answer,
            #[cfg(any(desktop, target_env = "ohos"))]
            ssh_auth::ssh_agent_identities,
            #[cfg(target_env = "ohos")]
            ssh_auth::ohos_agent::load_ssh_agent_key,
            #[cfg(target_env = "ohos")]
            ssh_auth::ohos_agent::clear_ssh_agent,
            #[cfg(desktop)]
            ssh_auth::ssh_pick_key_file,
            monitoring::ssh_monitor_start,
            monitoring::ssh_monitor_stop,
            monitoring::ssh_sample_resources,
            ssh_write,
            ssh_resize,
            ssh_transfer_mode,
            ssh_session_dependents,
            ssh_disconnect,
            terminal_files::terminal_pick_sources,
            terminal_files::terminal_pick_destination,
            terminal_files::terminal_receive_file,
            terminal_files::terminal_read_file,
            terminal_files::terminal_write_file,
            terminal_files::terminal_finish_file,
            terminal_files::terminal_clear_files,
            sftp::sftp_attach,
            sftp::sftp_detach,
            sftp::sftp_list,
            sftp::sftp_change,
            sftp::sftp_read_text,
            sftp::sftp_save_text,
            sftp::sftp_bookmarks,
            sftp::sftp_set_bookmark,
            sftp::queue::transfer_list,
            sftp::queue::transfer_upload,
            sftp::queue::transfer_download,
            sftp::queue::transfer_cancel,
            sftp::queue::transfer_retry,
            sftp::queue::transfer_forget,
            storage::terminal_data::list_terminal_snippets,
            storage::terminal_data::save_terminal_snippet,
            storage::terminal_data::remove_terminal_snippet,
            storage::terminal_data::list_terminal_history,
            storage::terminal_data::remember_terminal_command,
            storage::terminal_data::clear_terminal_history,
            terminal_recording::start_terminal_recording,
            terminal_recording::stop_terminal_recording,
            terminal_schemes::list_terminal_schemes,
            terminal_schemes::import_terminal_scheme,
            #[cfg(desktop)]
            updates::check_app_update,
            #[cfg(desktop)]
            updates::install_app_update,
            #[cfg(target_env = "ohos")]
            ohos::open_ohos_link,
            #[cfg(target_env = "ohos")]
            ohos::ohos_folders_available,
            #[cfg(target_env = "ohos")]
            ohos::set_ohos_presentation,
            #[cfg(target_env = "ohos")]
            ohos::set_ohos_window_theme,
            #[cfg(target_env = "ohos")]
            ohos::ohos_title_button_area,
            #[cfg(target_env = "ohos")]
            ohos::set_ohos_back_enabled,
            #[cfg(all(mobile, not(target_env = "ohos")))]
            account::mobile_account,
            account::get_anyterm_account,
            #[cfg(any(desktop, target_env = "ohos"))]
            account::start_anyterm_sign_in,
            account::sign_out_anyterm,
            agent::assistant_terminal_excerpt,
            agent::run_agent_loop,
            agent::cancel_agent_loop,
            agent::confirm_assistant_tool_call,
            agent::run_assistant_command_direct,
            agent::get_agent_context_usage,
            agent::compact_agent_session,
            agent::clear_assistant_history,
            agent::validate_assistant_suggestion,
            agent::list_assistant_sessions,
            agent::create_assistant_session,
            agent::get_assistant_session_messages,
            agent::rename_assistant_session,
            agent::set_assistant_session_mode,
            agent::pin_assistant_session,
            agent::archive_assistant_session,
            agent::delete_assistant_session,
            agent::rewind_assistant_session,
            agent::export_assistant_session_markdown,
            agent::list_assistant_confirmation_rules,
            agent::delete_assistant_confirmation_rule,
            agent::list_ai_audit_log,
            agent::export_ai_audit_log,
            agent_provider::get_assistant_provider,
            agent_provider::save_assistant_provider,
            agent_provider::clear_assistant_provider,
            agent_provider::list_assistant_providers,
            agent_provider::save_assistant_provider_profile,
            agent_provider::delete_assistant_provider_profile,
            agent_provider::set_active_assistant_provider,
            agent_provider::toggle_assistant_provider_enabled,
            agent_provider::test_assistant_provider,
            agent_provider::sync_assistant_provider_models,
            agent_provider::add_assistant_model,
            agent_provider::delete_assistant_model,
            agent_provider::update_assistant_model,
            agent_provider::probe_assistant_model,
            agent_provider::get_assistant_config,
            agent_provider::save_assistant_config,
            agent_provider::resolve_model_reasoning_capability,
            #[cfg(target_os = "macos")]
            use_webview_clipboard_shortcuts,
            #[cfg(not(target_env = "ohos"))]
            terminal_clipboard::read_terminal_clipboard,
            terminal_clipboard::write_terminal_clipboard,
            terminal_context::get_assistant_command_rules,
            terminal_context::save_assistant_command_rules,
            mcp_bridge::get_mcp_state,
            #[cfg(target_env = "ohos")]
            mcp_bridge::copy_mcp_token,
            #[cfg(any(desktop, target_env = "ohos"))]
            mcp_bridge::save_mcp_access,
            #[cfg(any(desktop, target_env = "ohos"))]
            mcp_bridge::share_mcp_terminal,
            #[cfg(any(desktop, target_env = "ohos"))]
            mcp_bridge::resolve_mcp_request,
            mcp_bridge::get_mcp_audit
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            #[cfg(all(mobile, not(target_env = "ohos")))]
            if matches!(
                event,
                tauri::RunEvent::WindowEvent {
                    event: tauri::WindowEvent::Suspended,
                    ..
                }
            ) {
                storage::lock_on_screen_event(app);
                account::invalidate(app);
                app.state::<agent::Runtime>().cancel_all();
            }
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<desktop::Sessions>().shutdown();
                #[cfg(any(desktop, target_env = "ohos"))]
                {
                    app.state::<local_terminal::Sessions>().shutdown();
                    app.state::<desktop::Folders>().clear();
                }
                #[cfg(desktop)]
                {
                    app.state::<terminal_clipboard::TerminalClipboard>()
                        .shutdown();
                }
                app.state::<agent::Runtime>().cancel_all();
                mcp_bridge::stop(app);
            }
        });
}
