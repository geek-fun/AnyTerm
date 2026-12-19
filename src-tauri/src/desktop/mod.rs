//! Shared VNC and RDP transport for desktop tabs. The webview never receives an SSH socket.
mod frame;
mod profiles;
mod ra2;
mod rdp;
mod security;
mod tiles;

pub(crate) use profiles::*;
pub(crate) use rdp::devices::*;
pub(crate) use rdp::files::*;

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
    sync::{Arc, Mutex},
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

pub(crate) const SCHEMA: &str = "CREATE TABLE desktop_certificates (
    endpoint TEXT PRIMARY KEY, fingerprint TEXT NOT NULL
);
CREATE TABLE desktop_profiles (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, protocol TEXT NOT NULL,
    host TEXT NOT NULL, port INTEGER NOT NULL, username TEXT NOT NULL,
    tls INTEGER NOT NULL, ssh_host_id TEXT REFERENCES hosts(id) ON DELETE RESTRICT,
    keychain_id TEXT REFERENCES keychains(id) ON DELETE RESTRICT,
    resolution TEXT NOT NULL, preferences TEXT NOT NULL DEFAULT '{}'
);";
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
    Request(Vec<u8>),
}

impl Input {
    fn encode(self, bytes: &mut Vec<u8>) -> Result<()> {
        match self {
            Self::Request(message) => bytes.extend(message),
            Self::Sharing { .. } => {}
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

struct Session {
    protocol: Protocol,
    tx: mpsc::Sender<Vec<Input>>,
    ack: Arc<Notify>,
    cancel: Option<oneshot::Sender<()>>,
}

#[derive(Default)]
pub(crate) struct Sessions(Mutex<HashMap<String, Session>>);

impl Sessions {
    pub(crate) fn shutdown(&self) {
        if let Ok(mut map) = self.0.lock() {
            for session in map.values_mut() {
                // Dropping the sender wakes desktop_open even during a handshake.
                session.cancel.take();
            }
        }
    }
}

// A webview reload can discard its channel without invoking desktop_close.
async fn await_consumer(ack: &Notify) -> Result<()> {
    timeout(Duration::from_secs(120), ack.notified())
        .await
        .map_err(|_| Error::other(CLOSED))
}

fn request(desktop: &Desktop, full: bool) -> Vec<u8> {
    let mut bytes = vec![3, (!full) as u8, 0, 0, 0, 0];
    bytes.extend(desktop.width.to_be_bytes());
    bytes.extend(desktop.height.to_be_bytes());
    bytes
}

async fn run(
    stream: Stream,
    mut desktop: Desktop,
    fingerprint: Option<String>,
    output: Channel<Response>,
    ack: Arc<Notify>,
    tx: mpsc::Sender<Vec<Input>>,
    mut input: mpsc::Receiver<Vec<Input>>,
) -> Result<()> {
    let (reader, mut writer) = tokio::io::split(stream);
    let mut reader = BufReader::new(reader);
    let send = |bytes| {
        output
            .send(Response::new(bytes))
            .map_err(|_| Error::other(CLOSED))
    };
    let mut init = vec![1];
    init.extend(desktop.width.to_be_bytes());
    init.extend(desktop.height.to_be_bytes());
    if let Some(pin) = fingerprint {
        init.extend(pin.as_bytes());
    }
    send(init)?;
    writer.write_all(&request(&desktop, true)).await?;
    let sharing = std::sync::atomic::AtomicBool::new(false);
    let receive = async {
        loop {
            let full = match reader.read_u8().await? {
                0 => {
                    let (frame, resized) = desktop.update(&mut reader).await?;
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
                    if !sharing.load(std::sync::atomic::Ordering::Acquire) {
                        continue;
                    }
                    send(bytes)?;
                    None
                }
                _ => return Err(invalid()),
            };
            // Keep at most one unconsumed payload in the webview IPC queue.
            await_consumer(&ack).await?;
            if let Some(full) = full {
                if std::mem::take(&mut desktop.layout_changed) {
                    send(packet(5, &desktop.displays)?)?;
                    await_consumer(&ack).await?;
                }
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
                match event {
                    Input::Sharing { enabled } => {
                        sharing.store(enabled, std::sync::atomic::Ordering::Release)
                    }
                    Input::Clipboard { .. }
                        if !sharing.load(std::sync::atomic::Ordering::Acquire) =>
                    {
                        continue
                    }
                    _ => event.encode(&mut bytes)?,
                }
            }
            writer.write_all(&bytes).await?;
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
    let (cancel, cancelled) = oneshot::channel();
    let ack = Arc::new(Notify::new());
    {
        let mut map = sessions.0.lock().map_err(|_| CLOSED)?;
        if map.contains_key(&id) || map.len() >= 10 {
            return Err("VNC_LIMIT".into());
        }
        map.insert(
            id.clone(),
            Session {
                protocol: target.profile.protocol,
                tx: tx.clone(),
                ack: ack.clone(),
                cancel: Some(cancel),
            },
        );
    }
    let connection = async {
        crate::account::require(&app).await.map_err(Error::other)?;
        let mut target = target;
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
                run(stream, desktop, fingerprint, output, ack, tx, input).await
            }
            Protocol::Rdp => {
                // Keep synchronous bitmap decoding off Tokio's I/O workers. Dropping
                // the stop sender also interrupts a blocked TLS read on tab close.
                let app = app.clone();
                let (stop, stopped) = oneshot::channel::<()>();
                let result = tokio::task::spawn_blocking(move || {
                    tokio::runtime::Handle::current().block_on(async move {
                        tokio::select! {
                            result = rdp::run(app, stream, endpoint, target, output, ack, input) => result,
                            _ = stopped => Ok(()),
                        }
                    })
                }).await.map_err(|_| Error::other(CLOSED))?;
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
        _ = cancelled => Ok(()),
        error = expiry => Err(error),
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
    let tx = {
        let map = sessions.0.lock().map_err(|_| CLOSED)?;
        let session = map.get(&id).ok_or(CLOSED)?;
        if matches!(events.as_slice(), [Input::Ack]) {
            session.ack.notify_one();
            return Ok(());
        }
        session.tx.clone()
    };
    if events
        .iter()
        .any(|event| matches!(event, Input::Clipboard { text } if text.len() > MAX_TEXT))
    {
        return Err("VNC_LIMIT".into());
    }
    tx.send(events).await.map_err(|_| CLOSED.into())
}

#[tauri::command]
pub(crate) fn desktop_close(
    sessions: State<'_, Sessions>,
    id: String,
) -> std::result::Result<(), String> {
    if let Some(session) = sessions.0.lock().map_err(|_| CLOSED)?.get_mut(&id) {
        if let Some(cancel) = session.cancel.take() {
            let _ = cancel.send(());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
