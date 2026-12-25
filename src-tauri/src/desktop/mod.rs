//! Shared VNC and RDP transport for desktop tabs. The webview never receives an SSH socket.
mod frame;
mod profiles;
mod ra2;
mod rdp;
mod security;
mod tiles;
mod windows;

pub(crate) use profiles::*;
pub(crate) use rdp::devices::*;
pub(crate) use rdp::files::*;
pub(crate) use windows::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TerminationReason {
    UserDisconnect,
    LocalTakeover,
    ServerEnded,
    TunnelLost,
    EntitlementExpired,
    PermissionRevoked,
    NetworkLoss,
    AuthFailed,
    Unknown,
}

impl TerminationReason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::UserDisconnect => "userDisconnect",
            Self::LocalTakeover => "localTakeover",
            Self::ServerEnded => "serverEnded",
            Self::TunnelLost => "tunnelLost",
            Self::EntitlementExpired => "entitlementExpired",
            Self::PermissionRevoked => "permissionRevoked",
            Self::NetworkLoss => "networkLoss",
            Self::AuthFailed => "authFailed",
            Self::Unknown => "unknown",
        }
    }

    pub(crate) fn retryable(self) -> bool {
        matches!(self, Self::NetworkLoss | Self::TunnelLost)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TerminationInfo {
    pub reason: TerminationReason,
    pub retryable: bool,
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DesktopDiagnostics {
    pub latency_ms: Option<u32>,
    pub bytes_per_sec: Option<u64>,
    pub fps: Option<f32>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ViewOnlyState {
    pub view_only: bool,
}

pub(super) struct DiagnosticsTracker {
    window_start: std::time::Instant,
    frames: u32,
    bytes: u64,
    last_request: Option<std::time::Instant>,
    last_latency_ms: Option<u32>,
}

impl DiagnosticsTracker {
    pub(super) fn new() -> Self {
        Self {
            window_start: std::time::Instant::now(),
            frames: 0,
            bytes: 0,
            last_request: None,
            last_latency_ms: None,
        }
    }

    pub(super) fn mark_request(&mut self) {
        self.last_request = Some(std::time::Instant::now());
    }

    pub(super) fn record_frame(&mut self, byte_count: usize) {
        self.frames = self.frames.saturating_add(1);
        self.bytes = self.bytes.saturating_add(byte_count as u64);
        if let Some(sent_at) = self.last_request.take() {
            let ms = sent_at.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
            self.last_latency_ms = Some(ms);
        }
    }

    pub(super) fn record_bytes(&mut self, byte_count: usize) {
        self.bytes = self.bytes.saturating_add(byte_count as u64);
    }

    pub(super) fn poll(&mut self) -> Option<DesktopDiagnostics> {
        let elapsed = self.window_start.elapsed();
        if elapsed < Duration::from_secs(1) {
            return None;
        }
        let secs = elapsed.as_secs_f32().max(0.001);
        let fps = Some(((self.frames as f32 / secs) * 10.0).round() / 10.0);
        let bytes_per_sec = Some(((self.bytes as f64 / f64::from(secs)).round()) as u64);
        self.window_start = std::time::Instant::now();
        self.frames = 0;
        self.bytes = 0;
        Some(DesktopDiagnostics {
            latency_ms: self.last_latency_ms,
            bytes_per_sec,
            fps,
        })
    }
}

#[derive(Default)]
pub(super) struct ViewHub {
    views: HashMap<String, Channel<Response>>,
    init: Option<Vec<u8>>,
    displays: Option<Vec<u8>>,
    mic: Option<Vec<u8>>,
    clipboard_available: Option<Vec<u8>>,
    view_only: Option<Vec<u8>>,
    diagnostics: Option<Vec<u8>>,
}

impl ViewHub {
    pub(super) fn new(primary: Channel<Response>, view_only: bool) -> Arc<Mutex<Self>> {
        let mut hub = Self::default();
        hub.views.insert("primary".into(), primary);
        hub.view_only = packet(10, &ViewOnlyState { view_only }).ok();
        Arc::new(Mutex::new(hub))
    }

    pub(super) fn broadcast(&mut self, bytes: Vec<u8>) -> Result<()> {
        match bytes.first().copied() {
            Some(1) => self.init = Some(bytes.clone()),
            Some(4) => self.clipboard_available = Some(bytes.clone()),
            Some(5) => self.displays = Some(bytes.clone()),
            Some(7) => self.mic = Some(bytes.clone()),
            Some(9) => self.diagnostics = Some(bytes.clone()),
            Some(10) => self.view_only = Some(bytes.clone()),
            _ => {}
        }
        if self.views.is_empty() {
            return Err(Error::other(CLOSED));
        }
        let mut alive = false;
        let mut dead = Vec::new();
        for (id, channel) in &self.views {
            if channel.send(Response::new(bytes.clone())).is_ok() {
                alive = true;
            } else {
                dead.push(id.clone());
            }
        }
        for id in dead {
            self.views.remove(&id);
        }
        if alive {
            Ok(())
        } else {
            Err(Error::other(CLOSED))
        }
    }

    pub(super) fn attach(&mut self, view_id: String, channel: Channel<Response>) -> Result<()> {
        for cached in [
            &self.init,
            &self.displays,
            &self.clipboard_available,
            &self.mic,
            &self.view_only,
            &self.diagnostics,
        ]
        .into_iter()
        .flatten()
        {
            let _ = channel.send(Response::new(cached.clone()));
        }
        self.views.insert(view_id, channel);
        Ok(())
    }

    pub(super) fn detach(&mut self, view_id: &str) {
        self.views.remove(view_id);
    }
}

pub(super) fn broadcast(hub: &Arc<Mutex<ViewHub>>, bytes: Vec<u8>) -> Result<()> {
    hub.lock()
        .map_err(|_| Error::other(CLOSED))?
        .broadcast(bytes)
}

pub(super) fn emit_termination(hub: &Arc<Mutex<ViewHub>>, info: &TerminationInfo) {
    if let Ok(bytes) = packet(8, info) {
        let _ = broadcast(hub, bytes);
    }
}

#[derive(Clone, PartialEq, Serialize)]
struct Display {
    id: u32,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
}
impl Display {
    fn fits(&self, w: u16, h: u16) -> bool {
        self.width > 0
            && self.height > 0
            && self.x.checked_add(self.width).is_some_and(|n| n <= w)
            && self.y.checked_add(self.height).is_some_and(|n| n <= h)
    }
}
fn packet(id: u8, value: &impl Serialize) -> Result<Vec<u8>> {
    let mut bytes = vec![id];
    serde_json::to_writer(&mut bytes, value)?;
    Ok(bytes)
}

use crate::{storage, SshSessions, CONNECT_TIMEOUT};
use frame::Desktop;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    io::{Error, Result},
    sync::{
        atomic::{AtomicBool, AtomicU16, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};
use tauri::{
    ipc::{Channel, Response},
    AppHandle, State,
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpStream,
    sync::{mpsc, oneshot, Notify},
    time::timeout,
};
use zeroize::Zeroizing;

const MAX_TEXT: usize = 1_048_576;
const CLOSED: &str = "VNC_CLOSED";
const ENCODINGS: &[i32] = &[1, 16, 5, 0];

trait Socket: AsyncRead + AsyncWrite + Send + Sync + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Sync + Unpin> Socket for T {}
type Stream = Box<dyn Socket>;

fn invalid() -> Error {
    Error::other("VNC_PROTOCOL")
}

async fn raw(io: &mut (impl AsyncRead + Unpin), rgba: &mut [u8]) -> Result<()> {
    io.read_exact(rgba).await?;
    for alpha in rgba.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    Ok(())
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Protocol {
    Vnc,
    Rdp,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Target {
    #[serde(flatten)]
    profile: Profile,
    ssh_session: Option<String>,
    #[serde(default)]
    microphone: bool,
    folder: Option<String>,
    trust: Option<String>,
    #[serde(default)]
    view_only: bool,
    password: Zeroizing<String>,
}

async fn transport(ssh: &SshSessions, target: &Target) -> Result<(Stream, String)> {
    let host = target
        .profile
        .host
        .trim()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let port = target.profile.port;
    if host.is_empty() || host.len() > 255 || port == 0 {
        return Err(invalid());
    }
    let protocol = target.profile.protocol.name();
    if let Some(host_id) = &target.profile.ssh_host_id {
        let id = target
            .ssh_session
            .as_ref()
            .ok_or_else(|| Error::other("VNC_SSH"))?;
        let (handle, label) = {
            let sessions = ssh.0.lock().await;
            let session = sessions
                .get(id)
                .filter(|session| &session.connection_id == host_id)
                .ok_or_else(|| Error::other("VNC_SSH"))?;
            (session.handle.clone(), session.host_identity.label())
        };
        let channel = handle
            .channel_open_direct_tcpip("127.0.0.1", port.into(), "127.0.0.1", 0)
            .await
            .map_err(|_| Error::other("VNC_SSH"))?;
        Ok((
            Box::new(channel.into_stream()),
            format!("{protocol}/ssh/{label}/{port}"),
        ))
    } else {
        let stream = TcpStream::connect((host.as_str(), port))
            .await
            .map_err(|_| Error::other("VNC_CONNECT"))?;
        stream.set_nodelay(true)?;
        Ok((Box::new(stream), format!("{protocol}/direct/{host}/{port}")))
    }
}

// Never replace a stored pin, including when two tabs approve different certificates.
fn check_pin(
    db: &Connection,
    endpoint: &str,
    fingerprint: Option<&str>,
    trust: Option<&str>,
) -> std::result::Result<(), &'static str> {
    let saved: Option<String> = db
        .query_row(
            "SELECT fingerprint FROM desktop_certificates WHERE endpoint=?1",
            [endpoint],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| storage::DB_ERROR)?;
    match (saved.as_deref(), fingerprint) {
        (Some(old), Some(new)) if old == new => Ok(()),
        (Some(_), _) => Err("VNC_CHANGED"),
        (None, None) => Ok(()),
        (None, Some(new)) if trust == Some(new) => {
            db.execute(
                "INSERT INTO desktop_certificates VALUES (?1, ?2)",
                [endpoint, new],
            )
            .map_err(|_| storage::DB_ERROR)?;
            Ok(())
        }
        _ => Err("VNC_TRUST"),
    }
}

async fn approve(
    app: AppHandle,
    endpoint: String,
    fingerprint: Option<&str>,
    trust: Option<String>,
) -> Result<()> {
    let presented = fingerprint.map(str::to_owned);
    storage::blocking(app, move |storage| {
        check_pin(
            &storage.db,
            &endpoint,
            presented.as_deref(),
            trust.as_deref(),
        )
    })
    .await
    .map_err(|code| match code.as_str() {
        "VNC_TRUST" => Error::other(format!("VNC_TRUST:{}", fingerprint.unwrap_or_default())),
        _ => Error::other(code),
    })
}

async fn connect_vnc(
    app: AppHandle,
    stream: Stream,
    endpoint: String,
    target: Target,
) -> Result<(Stream, Desktop, Option<String>)> {
    if target.profile.preferences.rsa != RsaMode::Off {
        let (mut io, pin) = ra2::connect(app, stream, endpoint, &target).await?;
        let desktop = Desktop::init(&mut io, ENCODINGS).await?;
        return Ok((io, desktop, Some(pin)));
    }
    if target.password.len() > 8 {
        return Err(Error::other("VNC_PASSWORD"));
    }
    let mut negotiated = security::negotiate(
        stream,
        &target.profile.host,
        target.profile.tls,
        !target.password.is_empty(),
    )
    .await?;
    approve(
        app,
        endpoint,
        negotiated.fingerprint.as_deref(),
        target.trust,
    )
    .await?;
    negotiated.authenticate(&target.password).await?;
    let desktop = Desktop::init(&mut negotiated.io, ENCODINGS).await?;
    Ok((negotiated.io, desktop, negotiated.fingerprint))
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum Input {
    Key {
        down: bool,
        keysym: u32,
        scan: Option<u16>,
    },
    Pointer {
        mask: u8,
        x: u16,
        y: u16,
    },
    Clipboard {
        text: String,
    },
    Ack,
    Active {
        enabled: bool,
    },
    ReceiveFiles,
    CancelTransfer,
    #[serde(skip)]
    Offer(Box<Offer>),
    Microphone {
        enabled: bool,
    },
    Sharing {
        enabled: bool,
    },
    #[serde(skip)]
    ViewOnly {
        enabled: bool,
    },
    #[serde(skip)]
    RefreshFrame,
    #[serde(skip)]
    Request(Vec<u8>),
}

impl Input {
    pub(crate) fn blocked_in_view_only(&self) -> bool {
        matches!(
            self,
            Self::Key { .. }
                | Self::Pointer { .. }
                | Self::Clipboard { .. }
                | Self::ReceiveFiles
                | Self::Offer(_)
                | Self::Microphone { enabled: true }
                | Self::Sharing { enabled: true }
        )
    }

    fn encode(self, bytes: &mut Vec<u8>) -> Result<()> {
        match self {
            Self::Request(message) => bytes.extend(message),
            Self::Sharing { .. } | Self::ViewOnly { .. } | Self::RefreshFrame => {}
            Self::Key { down, keysym, .. } => {
                bytes.extend([4, down as u8, 0, 0]);
                bytes.extend(keysym.to_be_bytes());
            }
            Self::Pointer { mask, x, y } => {
                bytes.extend([5, mask]);
                bytes.extend(x.to_be_bytes());
                bytes.extend(y.to_be_bytes());
            }
            Self::Clipboard { text } if text.len() <= MAX_TEXT => {
                bytes.extend([6, 0, 0, 0]);
                bytes.extend((text.chars().count() as u32).to_be_bytes());
                bytes.extend(text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')));
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }
}

pub(crate) struct Session {
    pub(crate) protocol: Protocol,
    security: &'static str,
    pub(crate) connection_id: String,
    pub(crate) ssh_session: Option<String>,
    pub(crate) view_only: Arc<AtomicBool>,
    pub(crate) views: Arc<Mutex<ViewHub>>,
    pub(crate) tx: mpsc::Sender<Vec<Input>>,
    ack: Arc<Notify>,
    cancel: Option<oneshot::Sender<TerminationReason>>,
}

impl Session {
    pub(crate) fn is_view_only(&self) -> bool {
        self.view_only.load(Ordering::Acquire)
    }
}

#[derive(Default)]
pub(crate) struct Sessions(pub(crate) Mutex<HashMap<String, Session>>);

impl Sessions {
    pub(crate) fn shutdown(&self) {
        if let Ok(mut map) = self.0.lock() {
            for session in map.values_mut() {
                if let Some(cancel) = session.cancel.take() {
                    let _ = cancel.send(TerminationReason::UserDisconnect);
                }
            }
        }
    }

    pub(crate) fn dependents_of_ssh(&self, ssh_session_id: &str) -> Vec<String> {
        let Ok(map) = self.0.lock() else {
            return Vec::new();
        };
        map.iter()
            .filter(|(_, s)| s.ssh_session.as_deref() == Some(ssh_session_id))
            .map(|(id, s)| {
                if s.connection_id.is_empty() {
                    id.clone()
                } else {
                    format!("{id}:{}", s.connection_id)
                }
            })
            .collect()
    }

    pub(crate) fn disconnect_by_ssh_session(&self, ssh_session_id: &str) -> Vec<String> {
        let mut closed = Vec::new();
        if let Ok(mut map) = self.0.lock() {
            for (id, session) in map.iter_mut() {
                if session.ssh_session.as_deref() == Some(ssh_session_id) {
                    closed.push(id.clone());
                    if let Some(cancel) = session.cancel.take() {
                        let _ = cancel.send(TerminationReason::TunnelLost);
                    }
                }
            }
        }
        closed
    }
}

// A webview reload can discard its channel without invoking desktop_close.
async fn await_consumer(ack: &Notify) -> Result<()> {
    timeout(Duration::from_secs(120), ack.notified())
        .await
        .map_err(|_| Error::other(CLOSED))
}

fn request_rect(width: u16, height: u16, full: bool) -> Vec<u8> {
    let mut bytes = vec![3, (!full) as u8, 0, 0, 0, 0];
    bytes.extend(width.to_be_bytes());
    bytes.extend(height.to_be_bytes());
    bytes
}

fn request(desktop: &Desktop, full: bool) -> Vec<u8> {
    request_rect(desktop.width, desktop.height, full)
}

async fn run(
    stream: Stream,
    mut desktop: Desktop,
    fingerprint: Option<String>,
    views: Arc<Mutex<ViewHub>>,
    view_only: Arc<AtomicBool>,
    ack: Arc<Notify>,
    tx: mpsc::Sender<Vec<Input>>,
    mut input: mpsc::Receiver<Vec<Input>>,
) -> Result<()> {
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = BufReader::new(reader);
    let send = |bytes: Vec<u8>| broadcast(&views, bytes);
    let mut init = vec![1];
    init.extend(desktop.width.to_be_bytes());
    init.extend(desktop.height.to_be_bytes());
    if let Some(pin) = fingerprint {
        init.extend(pin.as_bytes());
    }
    send(init)?;
    send(packet(
        10,
        &ViewOnlyState {
            view_only: view_only.load(Ordering::Acquire),
        },
    )?)?;
    let mut diag = DiagnosticsTracker::new();
    diag.mark_request();
    let fb_width = AtomicU16::new(desktop.width);
    let fb_height = AtomicU16::new(desktop.height);
    writer.write_all(&request(&desktop, true)).await?;
    let sharing = AtomicBool::new(false);
    let receive = async {
        loop {
            let full = match reader.read_u8().await? {
                0 => {
                    let (frame, resized) = desktop.update(&mut reader).await?;
                    fb_width.store(desktop.width, Ordering::Release);
                    fb_height.store(desktop.height, Ordering::Release);
                    diag.record_frame(frame.len());
                    send(frame)?;
                    Some(resized)
                }
                2 => continue, // Bell
                3 => {
                    reader.read_exact(&mut [0; 3]).await?;
                    let length = reader.read_u32().await? as usize;
                    if length > MAX_TEXT {
                        return Err(invalid());
                    }
                    let mut bytes = vec![2; length + 1];
                    reader.read_exact(&mut bytes[1..]).await?;
                    diag.record_bytes(length);
                    if view_only.load(Ordering::Acquire) || !sharing.load(Ordering::Acquire) {
                        continue;
                    }
                    send(bytes)?;
                    None
                }
                _ => return Err(invalid()),
            };
            // Keep at most one unconsumed payload in the webview IPC queue.
            await_consumer(&ack).await?;
            if let Some(stats) = diag.poll() {
                send(packet(9, &stats)?)?;
                await_consumer(&ack).await?;
            }
            if let Some(full) = full {
                if std::mem::take(&mut desktop.layout_changed) {
                    send(packet(5, &desktop.displays)?)?;
                    await_consumer(&ack).await?;
                }
                diag.mark_request();
                tx.send(vec![Input::Request(request(&desktop, full))])
                    .await
                    .map_err(|_| Error::other(CLOSED))?;
            }
        }
    };
    let transmit = async {
        while let Some(events) = input.recv().await {
            let mut bytes = Vec::new();
            for event in events {
                let locked = view_only.load(Ordering::Acquire);
                match event {
                    Input::ViewOnly { enabled } => {
                        view_only.store(enabled, Ordering::Release);
                        if enabled {
                            sharing.store(false, Ordering::Release);
                        }
                        let _ = send(packet(10, &ViewOnlyState { view_only: enabled })?);
                    }
                    Input::RefreshFrame => {
                        let w = fb_width.load(Ordering::Acquire);
                        let h = fb_height.load(Ordering::Acquire);
                        bytes.extend(request_rect(w, h, true));
                    }
                    Input::Sharing { enabled } => {
                        sharing.store(enabled && !locked, Ordering::Release);
                    }
                    other if locked && other.blocked_in_view_only() => continue,
                    Input::Clipboard { .. } if !sharing.load(Ordering::Acquire) => continue,
                    other => other.encode(&mut bytes)?,
                }
            }
            if !bytes.is_empty() {
                writer.write_all(&bytes).await?;
            }
        }
        Ok(())
    };
    // A key press must never cancel a partially read RFB message.
    tokio::select! {
        result = receive => result,
        result = transmit => result,
    }
}

// Some desktop environments expose a file clipboard as a list of local paths
// in text/plain too. A text-only share must never advertise those paths.
#[tauri::command]
pub(crate) async fn desktop_read_text(
    state: State<'_, crate::terminal_clipboard::TerminalClipboard>,
) -> std::result::Result<Option<String>, String> {
    state
        .with_clipboard(|clipboard| {
            if clipboard
                .get()
                .file_list()
                .is_ok_and(|paths| !paths.is_empty())
            {
                return Ok(None);
            }
            match clipboard.get_text() {
                Ok(text) => Ok(Some(text)),
                Err(arboard::Error::ContentNotAvailable) => Ok(None),
                Err(error) => Err(error),
            }
        })
        .map_err(|_| "RDP_CLIPBOARD".into())
}

#[tauri::command]
pub(crate) async fn desktop_open(
    app: AppHandle,
    sessions: State<'_, Sessions>,
    ssh: State<'_, SshSessions>,
    id: String,
    target: Target,
    output: Channel<Response>,
) -> std::result::Result<(), String> {
    let (tx, input) = mpsc::channel(32);
    let (cancel, cancelled) = oneshot::channel::<TerminationReason>();
    let ack = Arc::new(Notify::new());
    let initial_view_only = target.view_only || target.profile.preferences.view_only;
    let view_only = Arc::new(AtomicBool::new(initial_view_only));
    let views = ViewHub::new(output, initial_view_only);
    {
        let mut map = sessions.0.lock().map_err(|_| CLOSED)?;
        if map.contains_key(&id) || map.len() >= 10 {
            return Err("VNC_LIMIT".into());
        }
        map.insert(
            id.clone(),
            Session {
                protocol: target.profile.protocol,
                security: match (
                    target.profile.preferences.rsa,
                    target.ssh_session.is_some(),
                    target.profile.tls,
                ) {
                    (RsaMode::Encrypted, _, _) => "rsa",
                    (RsaMode::LoginOnly, _, _) => "sshRsa",
                    (_, true, true) => "sshTls",
                    (_, true, false) => "ssh",
                    (_, false, true) => "tls",
                    (_, false, false) => "plain",
                },
                connection_id: target.profile.id.clone(),
                ssh_session: target.ssh_session.clone(),
                view_only: view_only.clone(),
                views: views.clone(),
                tx: tx.clone(),
                ack: ack.clone(),
                cancel: Some(cancel),
            },
        );
    }
    let views_for_conn = views.clone();
    let view_only_for_conn = view_only.clone();
    let connection = async {
        // Enforce entitlement natively before credential resolution or network access.
        crate::account::require(&app).await.map_err(Error::other)?;
        let mut target = target;
        if initial_view_only {
            target.folder = None;
            target.microphone = false;
        }
        if !target.profile.id.is_empty() {
            let conn_id = target.profile.id.clone();
            let needs_repair = storage::blocking(app.clone(), move |storage| {
                match storage.connection_record(&conn_id) {
                    Ok(conn) => Ok(conn.repair_issue.is_some()),
                    Err("SSH_HOST_NOT_FOUND") => Ok(false),
                    Err(e) => Err(e),
                }
            })
            .await
            .map_err(Error::other)?;
            if needs_repair {
                return Err(Error::other("CONNECTION_NEEDS_REPAIR"));
            }
        }
        target
            .profile
            .validate()
            .map_err(|_| Error::other("DESKTOP_INVALID"))?;
        if let Some(keychain) = target.profile.keychain_id.clone() {
            target.password = storage::desktop_password(app.clone(), keychain)
                .await
                .map_err(Error::other)?;
        }
        let (stream, endpoint) = timeout(CONNECT_TIMEOUT, transport(&ssh, &target))
            .await
            .map_err(|_| Error::other("VNC_TIMEOUT"))??;
        match target.profile.protocol {
            Protocol::Vnc => {
                let (stream, desktop, fingerprint) = timeout(
                    CONNECT_TIMEOUT,
                    connect_vnc(app.clone(), stream, endpoint, target),
                )
                .await
                .map_err(|_| Error::other("VNC_TIMEOUT"))??;
                run(
                    stream,
                    desktop,
                    fingerprint,
                    views_for_conn,
                    view_only_for_conn,
                    ack,
                    tx,
                    input,
                )
                .await
            }
            Protocol::Rdp => {
                // Keep synchronous bitmap decoding off Tokio's I/O workers. Dropping
                // the stop sender also interrupts a blocked TLS read on tab close.
                let app = app.clone();
                let (stop, stopped) = oneshot::channel::<()>();
                let result = tokio::task::spawn_blocking(move || {
                    tokio::runtime::Handle::current().block_on(async move {
                        tokio::select! {
                            result = rdp::run(app, stream, endpoint, target, views_for_conn, view_only_for_conn, ack, input) => result,
                            _ = stopped => Ok(()),
                        }
                    })
                })
                .await
                .map_err(|_| Error::other(CLOSED))?;
                drop(stop);
                result
            }
        }
    };
    let expiry = async {
        loop {
            tokio::time::sleep(Duration::from_secs(60)).await;
            if let Err(code) = crate::account::require(&app).await {
                break Error::other(code);
            }
        }
    };
    let result = tokio::select! {
        result = connection => result,
        reason = cancelled => {
            let reason = reason.unwrap_or(TerminationReason::UserDisconnect);
            emit_termination(&views, &TerminationInfo {
                reason,
                retryable: reason.retryable(),
                detail: reason.as_str().to_owned(),
            });
            if reason == TerminationReason::UserDisconnect {
                Ok(())
            } else {
                Err(Error::other(format!("DESKTOP_TERMINATED:{}", reason.as_str())))
            }
        }
        error = expiry => {
            emit_termination(&views, &TerminationInfo {
                reason: TerminationReason::EntitlementExpired,
                retryable: false,
                detail: error.to_string(),
            });
            Err(error)
        }
    };
    sessions.0.lock().map_err(|_| CLOSED)?.remove(&id);
    result.map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn desktop_input(
    sessions: State<'_, Sessions>,
    id: String,
    events: Vec<Input>,
) -> std::result::Result<(), String> {
    if events.len() > 128 {
        return Err("VNC_LIMIT".into());
    }
    let (tx, is_view_only) = {
        let map = sessions.0.lock().map_err(|_| CLOSED)?;
        let session = map.get(&id).ok_or(CLOSED)?;
        if matches!(events.as_slice(), [Input::Ack]) {
            session.ack.notify_one();
            return Ok(());
        }
        (session.tx.clone(), session.is_view_only())
    };
    if is_view_only && events.iter().any(Input::blocked_in_view_only) {
        return Err("DESKTOP_VIEW_ONLY".into());
    }
    if events
        .iter()
        .any(|event| matches!(event, Input::Clipboard { text } if text.len() > MAX_TEXT))
    {
        return Err("VNC_LIMIT".into());
    }
    tx.send(events).await.map_err(|_| CLOSED.into())
}

#[tauri::command]
pub(crate) async fn desktop_set_view_only(
    sessions: State<'_, Sessions>,
    id: String,
    enabled: bool,
) -> std::result::Result<bool, String> {
    let tx = {
        let map = sessions.0.lock().map_err(|_| CLOSED)?;
        let session = map.get(&id).ok_or(CLOSED)?;
        session.view_only.store(enabled, Ordering::Release);
        session.tx.clone()
    };
    let mut events = vec![Input::ViewOnly { enabled }];
    if enabled {
        events.push(Input::Sharing { enabled: false });
        events.push(Input::Microphone { enabled: false });
        events.push(Input::CancelTransfer);
    }
    tx.send(events).await.map_err(|_| CLOSED.to_owned())?;
    Ok(enabled)
}

#[tauri::command]
pub(crate) async fn desktop_attach_view(
    sessions: State<'_, Sessions>,
    id: String,
    view_id: String,
    output: Channel<Response>,
) -> std::result::Result<(), String> {
    let tx = {
        let map = sessions.0.lock().map_err(|_| CLOSED)?;
        let session = map.get(&id).ok_or(CLOSED)?;
        session
            .views
            .lock()
            .map_err(|_| CLOSED)?
            .attach(view_id, output)
            .map_err(|_| CLOSED)?;
        session.tx.clone()
    };
    let _ = tx.send(vec![Input::RefreshFrame]).await;
    Ok(())
}

#[tauri::command]
pub(crate) fn desktop_detach_view(
    sessions: State<'_, Sessions>,
    id: String,
    view_id: String,
) -> std::result::Result<(), String> {
    if let Ok(map) = sessions.0.lock() {
        if let Some(session) = map.get(&id) {
            if let Ok(mut views) = session.views.lock() {
                views.detach(&view_id);
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn desktop_close(
    sessions: State<'_, Sessions>,
    id: String,
) -> std::result::Result<(), String> {
    if let Some(session) = sessions.0.lock().map_err(|_| CLOSED)?.get_mut(&id) {
        if let Some(cancel) = session.cancel.take() {
            let _ = cancel.send(TerminationReason::UserDisconnect);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
