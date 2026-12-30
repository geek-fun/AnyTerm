//! Direct TLS + CredSSP sessions. No legacy RDP security or automatic broker redirects.
mod clipboard;
#[cfg(any(desktop, target_env = "ohos"))]
pub(crate) mod devices;

pub(crate) mod files;
#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod loopback;
#[cfg(any(desktop, target_env = "ohos"))]
mod microphone;
#[cfg(any(test, target_env = "ohos"))]
mod ohos_audio;
mod platform;
mod presentation;
use super::{approve, security, Display, Input, Stream, Target};
#[cfg(any(desktop, target_env = "ohos"))]
use devices::Devices;
use ironrdp::{
    cliprdr::CliprdrClient,
    connector::{
        self, connection_activation::ConnectionActivationState, ClientConnector,
        ClientConnectorState, ConnectionOutcome, Credentials, DesktopSize,
    },
    core::WriteBuf,
    graphics::image_processing::PixelFormat,
    input::{Database, MouseButton, MousePosition, Operation, Scancode, WheelRotations},
    pdu::{
        gcc::{ConnectionType, KeyboardType, Monitor, RdpVersion},
        nego::{Cookie, NegoRequestData, SecurityProtocol},
        rdp::capability_sets::MajorPlatformType,
    },
    session::{image::DecodedImage, ActiveStageBuilder, ActiveStageOutput},
};
use ironrdp_egfx::client::{GraphicsPipelineClient, GraphicsPipelineHandler};
use ironrdp_tokio::{Framed, FramedWrite, NetworkClient, StreamWrapper, TokioFramed, TokioStream};
use std::{
    io::{Error, Result},
    sync::Arc,
    time::Duration,
};
use tauri::AppHandle;
use tokio::{
    sync::{mpsc, Notify},
    time::timeout,
};
use x509_cert::der::Decode;

#[cfg(all(mobile, not(target_env = "ohos")))]
struct Devices {
    app: Option<AppHandle>,
}

fn displays(monitors: &[Monitor], size: DesktopSize) -> Result<Vec<Display>> {
    let fail = || Error::other("RDP_LAYOUT");
    let left = monitors.iter().map(|m| m.left).min().ok_or_else(fail)?;
    let top = monitors.iter().map(|m| m.top).min().ok_or_else(fail)?;
    let coord =
        |val: i32, base: i32| u16::try_from(i64::from(val) - i64::from(base)).map_err(|_| fail());
    monitors
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let item = Display {
                id: i as u32,
                x: coord(m.left, left)?,
                y: coord(m.top, top)?,
                width: coord(m.right, m.left)?.checked_add(1).ok_or_else(fail)?,
                height: coord(m.bottom, m.top)?.checked_add(1).ok_or_else(fail)?,
            };
            if !item.fits(size.width, size.height) {
                return Err(fail());
            }
            Ok(item)
        })
        .collect()
}

impl Devices {
    async fn next_microphone(&mut self) -> Option<Vec<ironrdp::svc::SvcMessage>> {
        #[cfg(any(desktop, target_env = "ohos"))]
        {
            self.mic.recv().await
        }
        #[cfg(all(mobile, not(target_env = "ohos")))]
        {
            None
        }
    }
}

fn protocol_error() -> Error {
    Error::other("RDP_PROTOCOL")
}

// CredSSP uses the negotiated TLS public key. Keep authentication on this stream.
struct LocalAuth;
impl NetworkClient for LocalAuth {
    async fn send(
        &mut self,
        _: &connector::sspi::generator::NetworkRequest,
    ) -> connector::ConnectorResult<Vec<u8>> {
        Err(connector::general_err!(
            "External authentication services are disabled"
        ))
    }
}

// ActiveStage composites completed graphics frames into DecodedImage. With
// no external video decoder IronRDP only advertises codecs it can decode.
struct Graphics;
impl GraphicsPipelineHandler for Graphics {}

fn graphics_channels() -> ironrdp::dvc::DrdynvcClient {
    ironrdp::dvc::DrdynvcClient::new()
        .with_dynamic_channel_factory(ironrdp_egfx::CHANNEL_NAME, || {
            GraphicsPipelineClient::new(Box::new(Graphics), None)
        })
}

#[allow(deprecated)]
fn config(target: &Target) -> Result<connector::Config> {
    let profile = &target.profile;
    let (domain, username) = match profile.username.split_once('\\') {
        Some((domain, user)) => (Some(domain.to_owned()), user),
        None => (None, profile.username.as_str()),
    };
    if username.is_empty() || target.password.is_empty() {
        return Err(Error::other("RDP_AUTH"));
    }
    let (width, height) = profile
        .resolution
        .split_once('x')
        .ok_or_else(protocol_error)?;
    Ok(connector::Config {
        credentials: Credentials::UsernamePassword {
            username: username.to_owned(),
            password: target.password.to_string(),
        },
        domain,
        // enable_tls is the TLS-only fallback. HYBRID itself always requires TLS.
        enable_tls: false,
        enable_credssp: true,
        enable_standard_rdp_security: false,
        request_data: Some(NegoRequestData::Cookie(Cookie("AnyTerm".into()))),
        desktop_size: DesktopSize {
            width: width.parse().map_err(|_| protocol_error())?,
            height: height.parse().map_err(|_| protocol_error())?,
        },
        client_name: "AnyTerm".into(),
        client_dir: String::new(),
        client_build: 0,
        platform: if cfg!(windows) {
            MajorPlatformType::WINDOWS
        } else if cfg!(target_os = "macos") {
            MajorPlatformType::MACINTOSH
        } else {
            MajorPlatformType::UNIX
        },
        keyboard_type: KeyboardType::IBM_ENHANCED,
        keyboard_functional_keys_count: 12,
        keyboard_subtype: 0,
        keyboard_layout: 0,
        connection_type: ConnectionType::Lan,
        rdp_version: RdpVersion::V5_PLUS,
        enable_server_pointer: true,
        pointer_software_rendering: true,
        performance_flags: Default::default(),
        timezone_info: Default::default(),
        rail_support_level: ironrdp::pdu::rdp::capability_sets::RailSupportLevel::empty(),
        ime_file_name: String::new(),
        dig_product_id: String::new(),
        alternate_shell: String::new(),
        work_dir: String::new(),
        monitor_layout: None,
        monitor_extended_layout: None,
        desktop_scale_factor: 0,
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        relative_mouse_input: false,
        bitmap: None,
        remote_application_mode: false,
        hardware_id: None,
        autologon: true,
        enable_audio_playback: profile.preferences.sound,
        enable_audio_capture: target.microphone,
        redirect_multiple_audio_devices: false,
        audio_playback_mode: None,
        license_cache: None,
        dynamic_time_zone: None,
        compression_type: None,
        multitransport_flags: None,
        support_dyn_vc_gfx_protocol: true,
    })
}

fn connection_error(error: connector::ConnectorError) -> Error {
    use connector::ConnectorErrorKind;
    use std::error::Error as _;
    if let Some(io) = error
        .source()
        .and_then(|source| source.downcast_ref::<Error>())
    {
        return match io.kind() {
            std::io::ErrorKind::InvalidData => protocol_error(),
            std::io::ErrorKind::TimedOut => Error::other("VNC_TIMEOUT"),
            _ => Error::other("RDP_INTERRUPTED"),
        };
    }
    match error.kind() {
        ConnectorErrorKind::Negotiation(_) => Error::other("RDP_NLA"),
        ConnectorErrorKind::Credssp(_) | ConnectorErrorKind::AccessDenied => {
            Error::other("RDP_AUTH")
        }
        _ => protocol_error(),
    }
}

async fn connect(
    stream: Stream,
    target: Target,
    devices: &mut Devices,
    verify: impl AsyncFnOnce(&str, Option<String>) -> Result<()>,
) -> Result<(
    TokioFramed<Stream>,
    connector::ConnectionResult,
    String,
    Option<&'static str>,
)> {
    #[cfg(all(mobile, not(target_env = "ohos")))]
    let _ = devices;
    let cfg = config(&target)?;
    #[cfg(any(desktop, target_env = "ohos"))]
    let (cfg, destination) = {
        let mut cfg = cfg;
        devices.configure(&target, &mut cfg).await?;
        (cfg, devices.destination.clone())
    };
    #[cfg(all(mobile, not(target_env = "ohos")))]
    let destination = None;
    let connector = ClientConnector::new(cfg, ([127, 0, 0, 1], 0).into()).with_static_channel(
        CliprdrClient::new(Box::new(clipboard::Clipboard::new(destination))),
    );
    #[cfg(all(mobile, not(target_env = "ohos")))]
    let connector = connector.with_static_channel(graphics_channels());
    #[cfg(any(desktop, target_env = "ohos"))]
    let connector = devices.attach(connector, &target)?;
    let mut connector = connector;
    let mut plain = TokioFramed::new(stream);
    let upgrade = ironrdp_tokio::connect_begin(&mut plain, &mut connector)
        .await
        .map_err(|err| match err.kind() {
            connector::ConnectorErrorKind::Reason(_) => Error::other("RDP_NLA"),
            _ => connection_error(err),
        })?;
    let ClientConnectorState::EnhancedSecurityUpgrade { selected_protocol } = &connector.state
    else {
        return Err(protocol_error());
    };
    if !selected_protocol.intersects(SecurityProtocol::HYBRID | SecurityProtocol::HYBRID_EX) {
        return Err(Error::other("RDP_NLA"));
    }
    let (stream, extra) = plain.into_inner();
    if !extra.is_empty() {
        return Err(protocol_error());
    }
    let (tls, pin, der) = security::upgrade(stream, &target.profile.host).await?;
    verify(&pin, target.trust).await?;
    #[cfg(any(desktop, target_env = "ohos"))]
    devices.consume(target.folder)?;
    let cert = x509_cert::Certificate::from_der(&der).map_err(|_| protocol_error())?;
    let key = cert
        .tbs_certificate()
        .subject_public_key_info()
        .subject_public_key
        .as_bytes()
        .ok_or_else(protocol_error)?
        .to_vec();
    let upgraded = ironrdp_tokio::mark_as_upgraded(upgrade, &mut connector);
    let mut framed = Framed::<platform::Handshake>::new(platform::Handshake {
        io: TokioStream::from_inner(tls),
        system: None,
    });
    let connected = ironrdp_tokio::connect_finalize(
        upgraded,
        connector,
        &mut framed,
        &mut LocalAuth,
        target.profile.host.into(),
        key,
        None,
    )
    .await
    .and_then(ConnectionOutcome::into_connected)
    .map_err(connection_error)?;
    let (handshake, leftover) = framed.into_inner();
    let framed = TokioFramed::new_with_leftover(handshake.io.into_inner(), leftover);
    Ok((framed, connected, pin, handshake.system))
}

fn check_size(size: DesktopSize) -> Result<()> {
    if size.width == 0
        || size.height == 0
        || size.width > 8192
        || size.height > 8192
        || usize::from(size.width) * usize::from(size.height) > 16 * 1024 * 1024
    {
        return Err(Error::other("VNC_SIZE"));
    }
    Ok(())
}

fn image(size: DesktopSize) -> Result<DecodedImage> {
    check_size(size)?;
    Ok(DecodedImage::new(
        PixelFormat::RgbA32,
        size.width,
        size.height,
    ))
}

fn operations(event: Input, buttons: &mut u8, ops: &mut Vec<Operation>) {
    match event {
        Input::Key {
            down,
            scan: Some(code),
            ..
        } => {
            let code = Scancode::from_u16(code);
            ops.push(if down {
                Operation::KeyPressed(code)
            } else {
                Operation::KeyReleased(code)
            });
        }
        Input::Key { down, keysym, .. } => {
            if let Some(c) = char::from_u32(keysym & 0xffffff) {
                ops.push(if down {
                    Operation::UnicodeKeyPressed(c)
                } else {
                    Operation::UnicodeKeyReleased(c)
                });
            }
        }
        Input::Pointer { mask, x, y } => {
            ops.push(Operation::MouseMove(MousePosition { x, y }));
            for (bit, button) in [
                (1, MouseButton::Left),
                (2, MouseButton::Middle),
                (4, MouseButton::Right),
            ] {
                if (*buttons ^ mask) & bit != 0 {
                    ops.push(if mask & bit != 0 {
                        Operation::MouseButtonPressed(button)
                    } else {
                        Operation::MouseButtonReleased(button)
                    });
                }
            }
            *buttons = mask & 7;
            for (bit, units) in [(8, 120), (16, -120), (32, -120), (64, 120)] {
                if mask & bit != 0 {
                    ops.push(Operation::WheelRotations(WheelRotations {
                        is_vertical: bit < 32,
                        rotation_units: units,
                    }));
                }
            }
        }
        _ => {}
    }
}

pub(super) fn classify_termination(
    reason: &ironrdp::session::GracefulDisconnectReason,
    error_info: Option<u32>,
) -> super::TerminationInfo {
    use super::TerminationReason;
    use ironrdp::session::GracefulDisconnectReason;
    let detail = reason.description();
    let mapped = match error_info {
        // MS-RDPBCGR ERRINFO_DISCONNECTED_BY_OTHERCONNECTION
        Some(0x0000_0005) => TerminationReason::LocalTakeover,
        // MS-RDPBCGR RPC/admin/user logoff or idle/active timeouts
        Some(0x0000_0001 | 0x0000_0002 | 0x0000_0003 | 0x0000_0004 | 0x0000_000B | 0x0000_000C) => {
            TerminationReason::ServerEnded
        }
        // MS-RDPBCGR server denied / insufficient privileges / fresh credentials required
        Some(0x0000_0007 | 0x0000_0009 | 0x0000_000A | 0x0000_001C) => {
            TerminationReason::PermissionRevoked
        }
        _ => match reason {
            GracefulDisconnectReason::UserInitiated => TerminationReason::UserDisconnect,
            GracefulDisconnectReason::ServerInitiated => TerminationReason::ServerEnded,
            GracefulDisconnectReason::Other(desc) => {
                let lower = desc.to_ascii_lowercase();
                if lower.contains("another connection")
                    || lower.contains("other connection")
                    || lower.contains("replaced")
                {
                    TerminationReason::LocalTakeover
                } else if lower.contains("sessionlocked")
                    || lower.contains("session locked")
                    || lower.contains("privilege")
                    || lower.contains("denied")
                    || lower.contains("revoked")
                {
                    TerminationReason::PermissionRevoked
                } else if lower.contains("logoff")
                    || lower.contains("admin")
                    || lower.contains("timeout")
                    || lower.contains("server")
                {
                    TerminationReason::ServerEnded
                } else {
                    TerminationReason::Unknown
                }
            }
        },
    };
    super::TerminationInfo {
        reason: mapped,
        retryable: mapped.retryable(),
        detail,
    }
}

pub(super) async fn run(
    app: AppHandle,
    stream: Stream,
    observer: Option<std::net::TcpStream>,
    endpoint: String,
    target: Target,
    views: std::sync::Arc<std::sync::Mutex<super::ViewHub>>,
    view_only: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ack: Arc<Notify>,
    input: mpsc::Receiver<Vec<Input>>,
) -> Result<()> {
    #[cfg(any(desktop, target_env = "ohos"))]
    let mut devices = Devices::new(Some(app.clone()));
    #[cfg(all(mobile, not(target_env = "ohos")))]
    let mut devices = Devices {
        app: Some(app.clone()),
    };
    let observation = crate::host_system::Target::rdp(
        target.profile.id.clone(),
        target.profile.host.clone(),
        target.profile.port,
        target.profile.ssh_host_id.clone(),
    );
    let system_app = app.clone();
    let (framed, session, pin, system) = timeout(
        Duration::from_secs(35),
        connect(stream, target, &mut devices, async move |pin, trust| {
            approve(app, endpoint, Some(pin), trust).await
        }),
    )
    .await
    .map_err(|_| Error::other("VNC_TIMEOUT"))??;
    if let Some(name) = system {
        tauri::async_runtime::spawn(observation.record(system_app, name.to_owned()));
    }
    drive(
        framed, session, pin, devices, views, view_only, ack, input, observer,
    )
    .await
}

fn revoke_view_only_channels(
    devices: &mut Devices,
    stage: &mut ironrdp::session::ActiveStage,
) -> Result<Option<Vec<u8>>> {
    clipboard::revoke(stage);
    #[cfg(any(desktop, target_env = "ohos"))]
    {
        devices.set_mic(false);
        devices.withdraw_folder(stage)
    }
    #[cfg(all(mobile, not(target_env = "ohos")))]
    {
        let _ = devices;
        Ok(None)
    }
}

async fn notify_resize(
    views: &Arc<std::sync::Mutex<super::ViewHub>>,
    ack: &Notify,
    (width, height): (u16, u16),
) -> Result<()> {
    let mut resize = vec![0, 2, 0, 0, 0, 0];
    resize.extend(width.to_be_bytes());
    resize.extend(height.to_be_bytes());
    super::broadcast_resize(views, resize, width, height)?;
    super::await_consumer(ack).await
}

async fn drive(
    mut framed: TokioFramed<Stream>,
    session: connector::ConnectionResult,
    pin: String,
    mut devices: Devices,
    views: std::sync::Arc<std::sync::Mutex<super::ViewHub>>,
    view_only: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ack: Arc<Notify>,
    mut input: mpsc::Receiver<Vec<Input>>,
    observer: Option<std::net::TcpStream>,
) -> Result<()> {
    use std::sync::atomic::Ordering;
    let mut pixels = image(session.desktop_size)?;
    let mut viewport = (pixels.width(), pixels.height());
    let mut stage = ActiveStageBuilder {
        static_channels: session.static_channels,
        user_channel_id: session.user_channel_id,
        io_channel_id: session.io_channel_id,
        message_channel_id: session.message_channel_id,
        share_id: session.share_id,
        compression_type: session.compression_type,
        enable_server_pointer: session.enable_server_pointer,
        pointer_software_rendering: session.pointer_software_rendering,
    }
    .build();
    let send = |bytes: Vec<u8>| super::broadcast(&views, bytes);
    let mut init = vec![1];
    init.extend(pixels.width().to_be_bytes());
    init.extend(pixels.height().to_be_bytes());
    init.extend(pin.as_bytes());
    send(init)?;
    send(super::packet(
        10,
        &super::ViewOnlyState {
            view_only: view_only.load(Ordering::Acquire),
        },
    )?)?;
    let layout = session.monitor_layout.as_ref().map(|data| &data.monitors);
    #[cfg(any(desktop, target_env = "ohos"))]
    let layout = layout.or_else(|| {
        devices
            .requested
            .as_ref()
            .filter(|(_, s)| s.width == pixels.width() && s.height == pixels.height())
            .map(|(data, _)| &data.monitors)
    });
    if let Some(displays) = layout
        .filter(|l| l.len() > 1)
        .and_then(|l| displays(l, session.desktop_size).ok())
    {
        send(super::packet(5, &displays)?)?;
        super::await_consumer(&ack).await?;
    }
    let mut state = Database::new();
    let mut buttons = 0;
    #[cfg(any(desktop, target_env = "ohos"))]
    let mut mic_status = 0;
    let mut diag = super::DiagnosticsTracker::new();
    let mut tick = super::DiagnosticsTracker::timer();
    let mut video = presentation::Presentation::default();
    loop {
        let results = tokio::select! {
            ready = video.ready(&ack) => {
                ready?;
                send(video.take(&pixels))?;
                diag.record_frame();
                continue;
            }
            pdu = framed.read_pdu() => {
                let (action, data) = pdu?;
                // The native switch may arrive while the decoder is waiting on the socket.
                // Revoke before processing even an already-queued drive request.
                if view_only.load(Ordering::Acquire) {
                    if let Some(frame) = revoke_view_only_channels(&mut devices,&mut stage)? {
                        framed.write_all(&frame).await?;
                    }
                }
                diag.record_bytes(data.len());
                stage.process(&mut pixels, action, &data, framed.last_read_at())
            }
            _ = tick.tick() => {
                video.drain(&ack).await?;
                send(super::packet(9, &diag.sample(observer.as_ref()))?)?;
                super::await_consumer(&ack).await?;
                Ok(Vec::new())
            }
            Some(messages) = devices.next_microphone() => {
                #[cfg(any(desktop, target_env = "ohos"))]
                if !view_only.load(Ordering::Acquire) && devices.sending() {
                    let data = stage.encode_dvc_messages(messages).map_err(|_| protocol_error())?;
                    framed.write_all(&data).await?;
                }
                #[cfg(all(mobile, not(target_env = "ohos")))]
                let _ = messages;
                continue;
            }
            Some(events) = input.recv() => {
                let mut ops = Vec::new();
                let mut release = false;
                for event in events {
                    let locked = view_only.load(Ordering::Acquire);
                    match event {
                        Input::ViewOnly { enabled } => {
                            view_only.store(enabled, Ordering::Release);
                            if enabled {
                                if let Some(frame) = revoke_view_only_channels(&mut devices,&mut stage)? {
                                    framed.write_all(&frame).await?;
                                }
                                // A native lock can precede the webview's key-up and pointer-up events.
                                release = true;
                                buttons = 0;
                            }
                            send(super::packet(10, &super::ViewOnlyState { view_only: enabled })?)?;
                        }
                        Input::RefreshFrame => video.refresh(&pixels)?,
                        other if locked && other.blocked_in_view_only() => continue,
                        #[cfg(any(desktop, target_env = "ohos"))]
                        Input::Microphone { enabled } => devices.set_mic(enabled && !locked),
                        Input::Active { .. } | Input::Offer(_) | Input::ReceiveFiles
                        | Input::CancelTransfer | Input::Clipboard { .. } | Input::Sharing { .. } => {
                            clipboard::update(&mut stage, event);
                        }
                        other => operations(other, &mut buttons, &mut ops),
                    }
                }
                let events = if release { state.release_all() } else { state.apply(ops) };
                stage.process_fastpath_input(&mut pixels, &events)
            }
        }
        .map_err(|_| protocol_error())?;
        if let Some((width, height)) = stage.take_graphics_output_reset() {
            check_size(DesktopSize { width, height })?;
            video.drain(&ack).await?;
            video = presentation::Presentation::default();
            if viewport != (width, height) {
                viewport = (width, height);
                notify_resize(&views, &ack, viewport).await?;
            }
        }
        for result in results {
            match result {
                ActiveStageOutput::ResponseFrame(bytes) => framed.write_all(&bytes).await?,
                ActiveStageOutput::GraphicsUpdate(rect) => video.damage(&pixels, rect)?,
                ActiveStageOutput::DeactivateAll => {
                    let mut sequence = session.activation_factory.create();
                    let mut buffer = WriteBuf::new();
                    loop {
                        ironrdp_tokio::single_sequence_step(
                            &mut framed,
                            &mut sequence,
                            &mut buffer,
                        )
                        .await
                        .map_err(connection_error)?;
                        if let ConnectionActivationState::Finalized {
                            desktop_size,
                            share_id,
                            enable_server_pointer,
                            pointer_software_rendering,
                            static_channel_chunk_size,
                            ..
                        } = sequence.connection_activation_state()
                        {
                            if !stage.reactivate(
                                sequence.io_channel_id(),
                                sequence.user_channel_id(),
                                share_id,
                                enable_server_pointer,
                                pointer_software_rendering,
                                static_channel_chunk_size,
                            ) {
                                return Err(protocol_error());
                            }
                            video.drain(&ack).await?;
                            video = presentation::Presentation::default();
                            pixels = image(desktop_size)?;
                            viewport = (pixels.width(), pixels.height());
                            notify_resize(&views, &ack, viewport).await?;
                            if let Some(displays) = sequence
                                .monitor_layout()
                                .and_then(|layout| displays(&layout.monitors, desktop_size).ok())
                            {
                                send(super::packet(5, &displays)?)?;
                                super::await_consumer(&ack).await?;
                            }
                            break;
                        }
                    }
                }
                ActiveStageOutput::Terminate(reason) => {
                    let code = stage.take_server_error_info().map(|info| info.as_u32());
                    let info = classify_termination(&reason, code);
                    super::emit_termination(&views, &info);
                    return Err(Error::other(format!(
                        "DESKTOP_TERMINATED:{}",
                        info.reason.as_str()
                    )));
                }
                _ => {}
            }
        }
        #[cfg(any(desktop, target_env = "ohos"))]
        if mic_status != devices.forwarding.status() {
            mic_status = devices.forwarding.status();
            video.drain(&ack).await?;
            send(vec![7, mic_status])?;
            super::await_consumer(&ack).await?;
        }
        if view_only.load(Ordering::Acquire) {
            clipboard::revoke(&mut stage);
        }
        let updates = clipboard::drain(&mut stage, devices.app.as_ref())?;
        if let Some(status) = updates.status {
            video.drain(&ack).await?;
            send(super::packet(6, &status)?)?;
            super::await_consumer(&ack).await?;
        }
        for message in updates.frames {
            framed.write_all(&message).await?;
        }
        if let Some(available) = updates.availability {
            video.drain(&ack).await?;
            send(vec![4, u8::from(available)])?;
            super::await_consumer(&ack).await?;
        }
        if let Some(text) = updates.remote {
            let mut bytes = vec![3];
            bytes.extend(text.as_bytes());
            video.drain(&ack).await?;
            send(bytes)?;
            super::await_consumer(&ack).await?;
        }
    }
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;
    use crate::desktop::{Profile, Protocol, ViewHub};
    use tauri::ipc::{Channel, InvokeResponseBody};

    pub(super) fn fixture() -> Target {
        Target {
            profile: Profile {
                id: String::new(),
                name: String::new(),
                protocol: Protocol::Rdp,
                username: "fixture".into(),
                tls: true,
                resolution: "1280x720".into(),
                preferences: Default::default(),
                port: 43389,
                host: "127.0.0.1".into(),
                ssh_host_id: None,
                keychain_id: None,
            },
            ssh_session: None,
            microphone: false,
            folder: None,
            trust: None,
            view_only: false,
            password: String::from("sample37").into(),
        }
    }

    #[test]
    fn graphics_pipeline_is_registered_without_peripheral_redirection() {
        let target = fixture();
        assert!(config(&target).unwrap().support_dyn_vc_gfx_protocol);
        assert!(graphics_channels().has_registered_dvc::<GraphicsPipelineClient>());
        assert!(check_size(DesktopSize {
            width: 8192,
            height: 4096
        })
        .is_err());
        assert!(check_size(DesktopSize {
            width: 1920,
            height: 1080
        })
        .is_ok());
    }

    #[test]
    fn pointer_edges_survive_coalescing_and_held_input_can_be_released() {
        let mut buttons = 0;
        let mut state = Database::new();
        let mut ops = Vec::new();
        for mask in [1, 1, 0, 1, 0, 4] {
            operations(
                Input::Pointer {
                    mask,
                    x: 120,
                    y: 45,
                },
                &mut buttons,
                &mut ops,
            );
        }
        operations(
            Input::Key {
                down: true,
                keysym: 0xffe3,
                scan: Some(29),
            },
            &mut buttons,
            &mut ops,
        );
        let events = state.apply(ops);
        // A move, two left clicks, a right press and Control down.
        assert_eq!(events.len(), 7);
        assert!(state.is_mouse_button_pressed(MouseButton::Right));
        assert!(state.is_key_pressed(Scancode::from_u16(29)));
        assert_eq!(state.release_all().len(), 2);
        assert!(!state.is_mouse_button_pressed(MouseButton::Right));
        assert!(!state.is_key_pressed(Scancode::from_u16(29)));
    }

    #[test]
    fn requires_nla_and_never_offers_tls_only_or_legacy_security() {
        let mut target = fixture();
        target.profile.username = r"DOMAIN\user".into();
        let cfg = config(&target).unwrap();
        assert_eq!(cfg.domain.as_deref(), Some("DOMAIN"));
        assert!(cfg.enable_credssp && !cfg.enable_tls && !cfg.enable_standard_rdp_security);
        assert!(cfg.request_data.is_some());
    }

    #[tokio::test]
    async fn interrupted_negotiation_is_not_a_security_or_login_failure() {
        use tokio::io::{duplex, AsyncWriteExt};
        let (client, mut server) = duplex(1024);
        server.shutdown().await.unwrap();
        let error = connect(
            Box::new(client),
            fixture(),
            &mut Devices::new(None),
            async |_, _| panic!("no certificate was received"),
        )
        .await
        .err()
        .unwrap();
        assert_eq!(error.to_string(), "RDP_INTERRUPTED");
        let denied =
            connector::ConnectorError::new("logon", connector::ConnectorErrorKind::AccessDenied);
        assert_eq!(connection_error(denied).to_string(), "RDP_AUTH");
    }

    #[tokio::test]
    #[ignore = "requires a local TLS + NLA server and its test certificate"]
    async fn real_rdp_session() {
        let mut target = fixture();
        target.profile.preferences.sound = std::env::var_os("ANYTERM_TEST_RDP_SOUND").is_some();
        let seconds = std::env::var("ANYTERM_TEST_DESKTOP_SECONDS")
            .map(|value| value.parse::<u32>().unwrap())
            .unwrap_or(1);
        exercise_session(
            target,
            std::env::var("ANYTERM_TEST_RDP_CERT").unwrap(),
            seconds,
            std::env::var_os("ANYTERM_TEST_RDP_CLIPBOARD").is_some(),
            std::env::var_os("ANYTERM_TEST_RDP_MEDIA").is_some(),
        )
        .await;
    }

    pub(super) async fn exercise_session(
        target: Target,
        pin: String,
        seconds: u32,
        text: bool,
        media: bool,
    ) {
        let mut devices = Devices::new(None);
        let dir = tempfile::tempdir().unwrap();
        devices.destination = Some(dir.path().to_owned());
        let stream = tokio::net::TcpStream::connect(("127.0.0.1", target.profile.port))
            .await
            .unwrap();
        let observer = super::super::rtt::observe(&stream);
        let (framed, session, pin, _) = timeout(
            Duration::from_secs(20),
            connect(
                Box::new(stream),
                target,
                &mut devices,
                async |fingerprint, _| {
                    assert_eq!(fingerprint, pin);
                    Ok(())
                },
            ),
        )
        .await
        .unwrap()
        .unwrap();
        let (frames, mut rx) = mpsc::unbounded_channel();
        let output = Channel::new(move |body| {
            if let InvokeResponseBody::Raw(bytes) = body {
                frames.send(bytes).unwrap();
            }
            Ok(())
        });
        let ack = Arc::new(Notify::new());
        let (tx, input) = mpsc::channel(4);
        tx.send(vec![
            Input::Pointer {
                x: 42,
                y: 42,
                mask: 0,
            },
            Input::Key {
                keysym: 97,
                down: true,
                scan: Some(30),
            },
            Input::Key {
                keysym: 97,
                down: false,
                scan: Some(30),
            },
        ])
        .await
        .unwrap();
        let views = ViewHub::new(output, false);
        let view_only = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let drive = drive(
            framed,
            session,
            pin,
            devices,
            views,
            view_only,
            ack.clone(),
            input,
            observer,
        );
        let verify = async {
            assert_eq!(rx.recv().await.unwrap()[0], 1);
            let mut graphics = false;
            let mut clipboard = false;
            let mut round_trip = !media && !text;
            let mut downloading = false;
            let mut sent_image = false;
            let mut samples = 0;
            let mut mode_changes = 0;
            while !graphics || !clipboard || !round_trip || mode_changes < 2 || samples < seconds {
                let packet = rx.recv().await.unwrap();
                if packet[0] == 10 {
                    let state: serde_json::Value = serde_json::from_slice(&packet[1..]).unwrap();
                    if state["viewOnly"] == true {
                        mode_changes = 1;
                        tx.send(vec![Input::ViewOnly { enabled: false }])
                            .await
                            .unwrap();
                    } else if mode_changes == 1 {
                        mode_changes = 2;
                        graphics = false;
                        tx.send(vec![
                            Input::Pointer {
                                x: 77,
                                y: 86,
                                mask: 1,
                            },
                            Input::Pointer {
                                x: 77,
                                y: 86,
                                mask: 0,
                            },
                        ])
                        .await
                        .unwrap();
                    }
                    continue;
                }
                if packet[0] == 9 {
                    let stats: serde_json::Value = serde_json::from_slice(&packet[1..]).unwrap();
                    assert!(stats["bytesPerSec"].is_number() && stats["fps"].is_number());
                    samples += 1;
                    if samples >= seconds && mode_changes == 0 && clipboard && round_trip {
                        tx.send(vec![Input::ViewOnly { enabled: true }])
                            .await
                            .unwrap();
                    }
                }
                graphics |= packet.starts_with(&[0, 0]) && packet.len() > 10;
                if packet == [4, 1] {
                    clipboard = true;
                    if media {
                        let path = dir.path().join("test-upload.txt");
                        std::fs::write(&path, "AnyTerm").unwrap();
                        let mut upload = files::Upload::default();
                        upload.add(&path, "").unwrap();
                        tx.send(vec![Input::Offer(Box::new(files::Offer::Files(upload)))])
                            .await
                            .unwrap();
                    } else if !round_trip {
                        tx.send(vec![
                            Input::Sharing { enabled: true },
                            Input::Clipboard {
                                text: "from-client-中文".into(),
                            },
                        ])
                        .await
                        .unwrap();
                    }
                }
                if packet[0] == 6 && media {
                    let status: serde_json::Value = serde_json::from_slice(&packet[1..]).unwrap();
                    assert_ne!(status["state"], "failed");
                    assert_ne!(status["state"], "unsupported");
                    if status["receive"] == true && !downloading {
                        downloading = true;
                        tx.send(vec![Input::ReceiveFiles]).await.unwrap();
                    }
                    if status["state"] == "saved" && !sent_image {
                        let sub = dir
                            .path()
                            .read_dir()
                            .unwrap()
                            .filter_map(|f| f.ok())
                            .find(|e| e.path().is_dir())
                            .unwrap();
                        assert_eq!(
                            std::fs::read(sub.path().join("received.txt")).unwrap(),
                            b"server bytes"
                        );
                        let offer = files::image(arboard::ImageData {
                            width: 1,
                            height: 1,
                            bytes: vec![255, 0, 0, 255].into(),
                        })
                        .unwrap();
                        tx.send(vec![
                            Input::Offer(Box::new(offer)),
                            Input::Sharing { enabled: true },
                        ])
                        .await
                        .unwrap();
                        sent_image = true;
                    }
                }
                if packet[0] == 3 {
                    assert!(!media || sent_image);
                    assert_eq!(&packet[1..], "from-server-中文".as_bytes());
                    round_trip = true;
                }
                ack.notify_one();
            }
        };
        tokio::select! {
            result = drive => panic!("session exited early {result:?}"),
            result = timeout(Duration::from_secs(u64::from(seconds) + 15), verify) => result.unwrap(),
        }
    }
}
