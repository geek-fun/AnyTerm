//! Shared VNC and RDP transport for desktop tabs. The webview never receives an SSH socket.
mod frame;
mod profiles;
mod ra2;
mod rdp;
mod rtt;
mod security;
mod tiles;
#[cfg(desktop)]
mod windows;

pub(crate) use profiles::*;
#[cfg(any(desktop, target_env = "ohos"))]
pub(crate) use rdp::devices::*;
pub(crate) use rdp::files::*;
#[cfg(desktop)]
pub(crate) use windows::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum TerminationReason {
    UserDisconnect,
    LocalTakeover,
    ServerEnded,
    TunnelLost,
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

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ViewOnlyState {
    pub view_only: bool,
}

pub(super) struct DiagnosticsTracker {
    window_start: std::time::Instant,
    frames: u32,
    bytes: u64,
}

impl DiagnosticsTracker {
    pub(super) fn new() -> Self {
        Self {
            window_start: std::time::Instant::now(),
            frames: 0,
            bytes: 0,
        }
    }

    pub(super) fn timer() -> tokio::time::Interval {
        let period = Duration::from_secs(1);
        let mut timer = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        timer
    }

    pub(super) fn record_frame(&mut self) {
        self.frames = self.frames.saturating_add(1);
    }

    pub(super) fn record_bytes(&mut self, byte_count: usize) {
        self.bytes = self.bytes.saturating_add(byte_count as u64);
    }

    pub(super) fn sample(&mut self, observer: Option<&std::net::TcpStream>) -> DesktopDiagnostics {
        let elapsed = self.window_start.elapsed();
        let secs = elapsed.as_secs_f32().max(0.001);
        let fps = Some(((self.frames as f32 / secs) * 10.0).round() / 10.0);
        let bytes_per_sec = Some(((self.bytes as f64 / f64::from(secs)).round()) as u64);
        self.window_start = std::time::Instant::now();
        self.frames = 0;
        self.bytes = 0;
        DesktopDiagnostics {
            latency_ms: observer.and_then(rtt::milliseconds),
            bytes_per_sec,
            fps,
        }
    }
}

#[derive(Default)]
pub(super) struct ViewHub {
    views: HashMap<String, Channel<Response>>,
    resources: Option<Vec<u8>>,
    init: Option<Vec<u8>>,
    displays: Option<Vec<u8>>,
    mic: Option<Vec<u8>>,
    transfer: Option<Vec<u8>>,
    ended: bool,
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

    pub(super) fn broadcast(&mut self, mut bytes: Vec<u8>) -> Result<()> {
        match bytes.first().copied() {
            Some(1) => self.init = Some(bytes.clone()),
            Some(4) => self.clipboard_available = Some(bytes.clone()),
            Some(5) => self.displays = Some(bytes.clone()),
            Some(6) => self.transfer = Some(bytes.clone()),
            Some(8) => self.ended = true,
            Some(7) => self.mic = Some(bytes.clone()),
            Some(9) => self.diagnostics = Some(bytes.clone()),
            Some(10) => {
                if bytes
                    .get(1..)
                    .and_then(|data| serde_json::from_slice::<ViewOnlyState>(data).ok())
                    .is_some_and(|state| state.view_only)
                {
                    if let Some(resources) = self.resources.as_mut() {
                        // Folder and microphone grants cannot return with control.
                        resources[3..].fill(0);
                    }
                }
                self.view_only = Some(bytes.clone());
            }
            Some(11) => self.resources = Some(bytes.clone()),
            _ => {}
        }
        if self.views.is_empty() {
            return Err(Error::other(CLOSED));
        }
        let mut alive = false;
        let mut dead = Vec::new();
        for (index, (id, channel)) in self.views.iter().enumerate() {
            // The usual single-view case can move the pixel buffer straight into IPC.
            let payload = if index + 1 == self.views.len() {
                std::mem::take(&mut bytes)
            } else {
                bytes.clone()
            };
            if channel.send(Response::new(payload)).is_ok() {
                alive = true;
            } else {
                dead.push(id.clone());
            }
        }
        let lost_primary = dead.iter().any(|id| id == "primary");
        for id in dead {
            self.views.remove(&id);
        }
        if alive && !lost_primary {
            Ok(())
        } else {
            Err(Error::other(CLOSED))
        }
    }

    fn resize(&mut self, width: u16, height: u16) {
        if let Some(init) = &mut self.init {
            // Keep the pin and replay the current framebuffer size to new windows.
            init[1..3].copy_from_slice(&width.to_be_bytes());
            init[3..5].copy_from_slice(&height.to_be_bytes());
        }
        self.displays = None;
    }

    pub(super) fn attach(&mut self, view_id: String, channel: Channel<Response>) -> Result<()> {
        if self.ended || self.init.is_none() || view_id == "primary" {
            return Err(Error::other(CLOSED));
        }
        for cached in [
            &self.init,
            &self.displays,
            &self.clipboard_available,
            &self.transfer,
            &self.mic,
            &self.resources,
            &self.view_only,
            &self.diagnostics,
        ]
        .into_iter()
        .flatten()
        {
            channel
                .send(Response::new(cached.clone()))
                .map_err(|_| Error::other(CLOSED))?;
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

fn broadcast_resize(
    hub: &Arc<Mutex<ViewHub>>,
    bytes: Vec<u8>,
    width: u16,
    height: u16,
) -> Result<()> {
    let mut views = hub.lock().map_err(|_| Error::other(CLOSED))?;
    views.resize(width, height);
    views.broadcast(bytes)
}

fn report_driver_error(hub: &Arc<Mutex<ViewHub>>, error: Error) -> Error {
    use std::io::ErrorKind;
    let Ok(mut views) = hub.lock() else {
        return error;
    };
    // Handshake failures belong to the setup form. A graceful termination already
    // supplied a more precise reason, such as a local takeover, to every view.
    if views.init.is_none() || views.ended {
        return error;
    }
    let reason = match error.kind() {
        ErrorKind::ConnectionReset
        | ErrorKind::ConnectionAborted
        | ErrorKind::BrokenPipe
        | ErrorKind::UnexpectedEof
        | ErrorKind::TimedOut
        | ErrorKind::NotConnected
        | ErrorKind::NetworkUnreachable
        | ErrorKind::NetworkDown => TerminationReason::NetworkLoss,
        _ => TerminationReason::Unknown,
    };
    let info = TerminationInfo {
        reason,
        retryable: reason.retryable(),
        detail: reason.as_str().to_owned(),
    };
    if reason == TerminationReason::Unknown {
        // The primary receives the specific protocol error from desktop_open.
        // An earlier generic end packet would hide it on the connection form.
        views.detach("primary");
    }
    if let Ok(bytes) = packet(8, &info) {
        let _ = views.broadcast(bytes);
    }
    if reason == TerminationReason::NetworkLoss {
        Error::other(format!("DESKTOP_TERMINATED:{}", reason.as_str()))
    } else {
        error
    }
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
        atomic::{AtomicBool, AtomicU32, Ordering},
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

fn ssh_route<'a>(
    host: &str,
    saved: Option<&'a str>,
    session: Option<&'a str>,
) -> Result<Option<(&'a str, &'a str)>> {
    match (saved, session) {
        (None, None) => Ok(None),
        (owner, Some(id)) if host == "127.0.0.1" && !id.is_empty() => {
            Ok(Some((owner.unwrap_or_default(), id)))
        }
        _ => Err(Error::other("VNC_SSH")),
    }
}

#[test]
fn quick_ssh_routes_require_the_exact_unsaved_session() {
    assert_eq!(
        ssh_route("127.0.0.1", None, Some("q")).unwrap(),
        Some(("", "q"))
    );
    assert!(ssh_route("other", None, Some("q")).is_err());
    assert!(ssh_route("127.0.0.1", Some("h"), None).is_err());
    assert_eq!(
        ssh_route("127.0.0.1", Some("h"), Some("s")).unwrap(),
        Some(("h", "s"))
    );
    assert!(ssh_route("other", None, None).unwrap().is_none());
}

async fn transport(
    app: &AppHandle,
    ssh: &SshSessions,
    target: &Target,
) -> Result<(Stream, String, Option<std::net::TcpStream>)> {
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
    if let Some((host_id, id)) = ssh_route(
        &target.profile.host,
        target.profile.ssh_host_id.as_deref(),
        target.ssh_session.as_deref(),
    )? {
        // An edited saved login keeps its ID. Compare the authenticated user,
        // destination and ordered jumps before opening the loopback channel.
        let expected = if host_id.is_empty() {
            None
        } else {
            Some(crate::hosts::review_identity(app, host_id).map_err(|_| Error::other("VNC_SSH"))?)
        };
        let (handle, label) = {
            let sessions = ssh.0.lock().await;
            let session = sessions
                .get(id)
                .filter(|session| {
                    session.connection_id == host_id
                        && expected
                            .as_ref()
                            .is_none_or(|identity| identity == &session.host_identity)
                })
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
            None,
        ))
    } else {
        let stream = TcpStream::connect((host.as_str(), port))
            .await
            .map_err(|err| {
                #[cfg(target_vendor = "apple")]
                if matches!(
                    err.raw_os_error(),
                    Some(libc::EHOSTUNREACH | libc::EACCES | libc::EPERM)
                ) {
                    return Error::other("DESKTOP_NETWORK_PERMISSION");
                }
                let _ = err;
                Error::other("VNC_CONNECT")
            })?;
        stream.set_nodelay(true)?;
        let observer = rtt::observe(&stream);
        Ok((
            Box::new(stream),
            format!("{protocol}/direct/{host}/{port}"),
            observer,
        ))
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
    #[cfg(target_env = "ohos")]
    pub(crate) fn suspend_microphones(&self) {
        if let Ok(map) = self.0.lock() {
            for session in map.values().filter(|s| s.protocol == Protocol::Rdp) {
                let tx = session.tx.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = tx.send(vec![Input::Microphone { enabled: false }]).await;
                });
            }
        }
    }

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
    observer: Option<std::net::TcpStream>,
) -> Result<()> {
    let (reader, mut writer) = tokio::io::split(stream);
    // Count encoded RFB bytes consumed, excluding prefetch and expanded RGBA pixels.
    let mut reader = BufReader::new(reader).take(u64::MAX);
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
    let mut tick = DiagnosticsTracker::timer();
    let size = |width: u16, height: u16| (u32::from(width) << 16) | u32::from(height);
    let framebuffer = AtomicU32::new(size(desktop.width, desktop.height));
    writer.write_all(&request(&desktop, true)).await?;
    let sharing = AtomicBool::new(false);
    let receive = async {
        loop {
            // Only race the first byte. Dropping an in-progress rectangle read would
            // desynchronize the RFB stream. Incremental requests can stay idle indefinitely.
            let kind = tokio::select! {
                _ = tick.tick() => {
                    diag.record_bytes((u64::MAX - reader.limit()) as usize);
                    reader.set_limit(u64::MAX);
                    send(packet(9, &diag.sample(observer.as_ref()))?)?;
                    await_consumer(&ack).await?;
                    continue;
                }
                kind = reader.read_u8() => kind?,
            };
            let full = match kind {
                0 => {
                    let (frame, resized) = desktop.update(&mut reader).await?;
                    framebuffer.store(size(desktop.width, desktop.height), Ordering::Release);
                    diag.record_frame();
                    if resized {
                        broadcast_resize(&views, frame, desktop.width, desktop.height)?;
                    } else {
                        send(frame)?;
                    }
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
                    if view_only.load(Ordering::Acquire) || !sharing.load(Ordering::Acquire) {
                        continue;
                    }
                    send(bytes)?;
                    None
                }
                _ => return Err(invalid()),
            };
            // Request the next update while the webview paints. Do not decode it
            // until the previous packet is consumed: CopyRect depends on order.
            if let Some(full) = full {
                tx.send(vec![Input::Request(request(&desktop, full))])
                    .await
                    .map_err(|_| Error::other(CLOSED))?;
            }
            await_consumer(&ack).await?;
            if full.is_some() && std::mem::take(&mut desktop.layout_changed) {
                send(packet(5, &desktop.displays)?)?;
                await_consumer(&ack).await?;
            }
        }
    };
    let transmit = async {
        let mut held = std::collections::BTreeSet::new();
        let mut drag = None;
        while let Some(events) = input.recv().await {
            let mut bytes = Vec::new();
            for event in events {
                let locked = view_only.load(Ordering::Acquire);
                match event {
                    Input::ViewOnly { enabled } => {
                        view_only.store(enabled, Ordering::Release);
                        if enabled {
                            sharing.store(false, Ordering::Release);
                            // The native lock can overtake key-up or pointer-up in any view.
                            for keysym in std::mem::take(&mut held) {
                                Input::Key {
                                    down: false,
                                    keysym,
                                    scan: None,
                                }
                                .encode(&mut bytes)?;
                            }
                            if let Some((x, y)) = drag.take() {
                                Input::Pointer { mask: 0, x, y }.encode(&mut bytes)?;
                            }
                            writer.write_all(&bytes).await?;
                            bytes.clear();
                        }
                        send(packet(10, &ViewOnlyState { view_only: enabled })?)?;
                    }
                    Input::RefreshFrame => {
                        let dimensions = framebuffer.load(Ordering::Acquire);
                        let (w, h) = ((dimensions >> 16) as u16, dimensions as u16);
                        bytes.extend(request_rect(w, h, true));
                    }
                    Input::Sharing { enabled } => {
                        sharing.store(enabled && !locked, Ordering::Release);
                    }
                    other if locked && other.blocked_in_view_only() => continue,
                    Input::Clipboard { .. } if !sharing.load(Ordering::Acquire) => continue,
                    Input::Key { keysym, down, .. } => {
                        if down {
                            held.insert(keysym);
                        } else {
                            held.remove(&keysym);
                        }
                        event.encode(&mut bytes)?;
                    }
                    Input::Pointer { mask, x, y } => {
                        drag = (mask != 0).then_some((x, y));
                        event.encode(&mut bytes)?;
                    }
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
#[cfg(desktop)]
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

fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric())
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
    if !valid_session_id(&id) {
        return Err("DESKTOP_WINDOW_INVALID".into());
    }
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
        let mut target = target;
        #[cfg(all(mobile, not(target_env = "ohos")))]
        {
            // Preserve saved desktop preferences without granting peripherals on this device.
            target.profile.preferences.sound = false;
            target.profile.preferences.span = false;
            target.folder = None;
            target.microphone = false;
        }
        // Registration must precede the first await so a cancelled opener can close the slot.
        broadcast(
            &views_for_conn,
            vec![
                11,
                target.profile.preferences.sound as u8,
                target.profile.preferences.span as u8,
                (!initial_view_only && target.folder.is_some()) as u8,
                (!initial_view_only && target.microphone) as u8,
            ],
        )?;
        if initial_view_only {
            target.folder = None;
            target.microphone = false;
        }
        #[cfg(target_env = "ohos")]
        if target.microphone && target.profile.protocol == Protocol::Rdp {
            crate::ohos::microphone().await?;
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
        if let Some(id) = target.profile.keychain_id.clone() {
            let (username, password) =
                storage::desktop_credentials(app.clone(), id, target.profile.username.clone())
                    .await
                    .map_err(Error::other)?;
            target.profile.username = username;
            target.password = password;
        }
        target
            .profile
            .validate()
            .map_err(|_| Error::other("DESKTOP_INVALID"))?;
        let (stream, endpoint, observer) = timeout(CONNECT_TIMEOUT, transport(&app, &ssh, &target))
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
                    observer,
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
                            result = rdp::run(app, stream, observer, endpoint, target, views_for_conn, view_only_for_conn, ack, input) => result,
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
    let result = tokio::select! {
        result = connection => result.map_err(|error| report_driver_error(&views, error)),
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
    #[cfg(all(mobile, not(target_env = "ohos")))]
    if events.iter().any(|event| {
        matches!(
            event,
            Input::ReceiveFiles | Input::Microphone { enabled: true }
        )
    }) {
        return Err("RDP_PROTOCOL".into());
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
    set_view_only(&sessions, &id, enabled).await
}

async fn set_view_only(
    sessions: &Sessions,
    id: &str,
    enabled: bool,
) -> std::result::Result<bool, String> {
    let (tx, lock) = {
        let map = sessions.0.lock().map_err(|_| CLOSED)?;
        let session = map.get(id).ok_or(CLOSED)?;
        (session.tx.clone(), session.view_only.clone())
    };
    // Each protocol owns its teardown. Block new input before scheduling the lock,
    // and let the driver reopen input only when it reaches the unlock in order.
    if enabled {
        lock.store(true, Ordering::Release);
    }
    tx.send(vec![Input::ViewOnly { enabled }])
        .await
        .map_err(|_| CLOSED.to_owned())?;
    Ok(enabled)
}

#[cfg(desktop)]
#[tauri::command]
pub(crate) async fn desktop_attach_view(
    window: tauri::WebviewWindow,
    sessions: State<'_, Sessions>,
    id: String,
    view_id: String,
    output: Channel<Response>,
) -> std::result::Result<(), String> {
    if !windows::belongs_to_session(window.label(), &id) {
        return Err("DESKTOP_WINDOW_INVALID".into());
    }
    let (tx, hub) = {
        let map = sessions.0.lock().map_err(|_| CLOSED)?;
        let session = map.get(&id).ok_or(CLOSED)?;
        session
            .views
            .lock()
            .map_err(|_| CLOSED)?
            .attach(view_id.clone(), output)
            .map_err(|_| CLOSED)?;
        (session.tx.clone(), Arc::downgrade(&session.views))
    };
    // Closing a native window can destroy the webview without Vue unmounting.
    // Remove this exact attachment even if the user reopens the same window label.
    window.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            if let Some(hub) = hub.upgrade() {
                if let Ok(mut views) = hub.lock() {
                    views.detach(&view_id);
                }
            }
        }
    });
    tx.send(vec![Input::RefreshFrame])
        .await
        .map_err(|_| CLOSED.to_owned())
}

#[cfg(desktop)]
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

#[cfg(all(test, desktop))]
mod tests;
