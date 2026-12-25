//! A local RDP peer for the native session driver. All clipboard data is synthetic.
use super::tests::{exercise_session, fixture};
use ironrdp::cliprdr::{
    backend::{ClipboardMessage, CliprdrBackend, CliprdrBackendFactory},
    pdu::*,
};
use ironrdp_server::{
    BitmapUpdate, CliprdrServerFactory, Credentials, DesktopSize, DisplayContext, DisplayUpdate,
    KeyboardEvent, MouseButton, MouseEvent, PixelFormat, RdpServer, RdpServerDisplay,
    RdpServerDisplayUpdates, RdpServerInputHandler, ServerEvent, ServerEventSender, ServerResult,
    TlsIdentityCtx,
};
use sha2::{Digest, Sha256};
use std::{process::Command, sync::Arc};
use tokio::{
    net::TcpListener,
    sync::{mpsc::UnboundedSender, Notify},
};

#[derive(Default)]
struct InputProbe {
    typed: bool,
    released: bool,
    pressed: bool,
    clicked: Arc<Notify>,
}

impl RdpServerInputHandler for InputProbe {
    fn keyboard(&mut self, event: KeyboardEvent) {
        match event {
            KeyboardEvent::Pressed { code: 30, .. } => self.typed = true,
            KeyboardEvent::Released { code: 30, .. } => self.released = self.typed,
            _ => {}
        }
    }

    fn mouse(&mut self, event: MouseEvent) {
        if let MouseEvent::Button {
            x: 77,
            y: 86,
            button: MouseButton::Left,
            pressed,
        } = event
        {
            assert!(self.released, "missing remote key press or release");
            if !pressed && self.pressed {
                self.clicked.notify_one();
            }
            self.pressed = pressed;
        }
    }
}

struct Display(Arc<Notify>);

#[async_trait::async_trait]
impl RdpServerDisplay for Display {
    async fn size(&mut self) -> DesktopSize {
        DesktopSize {
            width: 1280,
            height: 720,
        }
    }

    async fn updates(
        &mut self,
        _: DisplayContext,
    ) -> ServerResult<Box<dyn RdpServerDisplayUpdates>> {
        Ok(Box::new(Self(self.0.clone())))
    }
}

#[async_trait::async_trait]
impl RdpServerDisplayUpdates for Display {
    async fn next_update(&mut self) -> ServerResult<Option<DisplayUpdate>> {
        // An arbitrary timer-driven frame could conceal dropped input. Paint only on a click.
        self.0.notified().await;
        Ok(Some(DisplayUpdate::Bitmap(BitmapUpdate {
            x: 0,
            y: 0,
            width: 64u16.try_into().unwrap(),
            height: 64u16.try_into().unwrap(),
            format: PixelFormat::BgrA32,
            data: [16, 64, 128, 255].repeat(64 * 64).into(),
            stride: 256usize.try_into().unwrap(),
        })))
    }
}

#[derive(Default)]
struct ClipboardFactory(Option<UnboundedSender<ServerEvent>>);

impl CliprdrServerFactory for ClipboardFactory {}

impl ServerEventSender for ClipboardFactory {
    fn set_sender(&mut self, sender: UnboundedSender<ServerEvent>) {
        self.0 = Some(sender);
    }
}

impl CliprdrBackendFactory for ClipboardFactory {
    fn build_cliprdr_backend(&self) -> Box<dyn CliprdrBackend> {
        Box::new(Clipboard(self.0.clone().unwrap()))
    }
}

#[derive(Debug)]
struct Clipboard(UnboundedSender<ServerEvent>);

ironrdp::core::impl_as_any!(Clipboard);

impl Clipboard {
    fn send(&self, event: ClipboardMessage) {
        self.0.send(ServerEvent::Clipboard(event)).unwrap();
    }
}

impl CliprdrBackend for Clipboard {
    fn temporary_directory(&self) -> &str {
        ""
    }
    fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
        ClipboardGeneralCapabilityFlags::STREAM_FILECLIP_ENABLED
            | ClipboardGeneralCapabilityFlags::FILECLIP_NO_FILE_PATHS
            | ClipboardGeneralCapabilityFlags::HUGE_FILE_SUPPORT_ENABLED
    }

    fn on_ready(&mut self) {}
    fn on_request_format_list(&mut self) {}
    fn on_process_negotiated_capabilities(&mut self, _: ClipboardGeneralCapabilityFlags) {}
    fn on_lock(&mut self, _: LockDataId) {}
    fn on_unlock(&mut self, _: LockDataId) {}

    fn on_remote_copy(&mut self, formats: &[ClipboardFormat]) {
        if let Some(format) = formats.iter().find(|format| {
            format.name() == Some(&ClipboardFormatName::FILE_LIST)
                || format.id() == ClipboardFormatId::CF_DIB
                || format.id() == ClipboardFormatId::CF_UNICODETEXT
        }) {
            self.send(ClipboardMessage::SendInitiatePaste(format.id()));
        }
    }

    fn on_remote_file_list(&mut self, files: &[FileDescriptor], _: Option<u32>) {
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "test-upload.txt");
        self.send(ClipboardMessage::SendFileContentsRequest(
            FileContentsRequest {
                stream_id: 1,
                index: 0,
                flags: FileContentsFlags::RANGE,
                position: 0,
                requested_size: 7,
                data_id: None,
            },
        ));
    }

    fn on_file_contents_response(&mut self, response: FileContentsResponse<'_>) {
        assert_eq!(response.data(), b"AnyTerm");
        let download = FileDescriptor::new("received.txt")
            .with_file_size(12)
            .with_attributes(ClipboardFileAttributes::NORMAL);
        self.send(ClipboardMessage::SendInitiateFileCopy(vec![download]));
    }

    fn on_file_contents_request(&mut self, request: FileContentsRequest) {
        self.send(ClipboardMessage::SendFileContentsResponse(
            FileContentsResponse::new_data_response(request.stream_id, b"server bytes".to_vec()),
        ));
    }

    fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
        let bytes = response.data();
        if bytes.starts_with(&40u32.to_le_bytes()) {
            // BITMAPINFOHEADER followed by the red test pixel in BGR order.
            assert_eq!(bytes[4..8], 1u32.to_le_bytes());
            assert_eq!(bytes[40..43], [0, 0, 255]);
        } else {
            assert_eq!(response.to_unicode_string().unwrap(), "from-client-中文");
        }
        self.send(ClipboardMessage::SendInitiateCopy(vec![
            ClipboardFormat::new(ClipboardFormatId::CF_UNICODETEXT),
        ]));
    }

    fn on_format_data_request(&mut self, _: FormatDataRequest) {
        self.send(ClipboardMessage::SendFormatData(
            FormatDataResponse::new_unicode_string("from-server-中文"),
        ));
    }
}

#[tokio::test]
#[ignore = "requires the openssl CLI to create a disposable TLS identity"]
async fn rdp_input_and_clipboard_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let cert = dir.path().join("cert.pem");
    let key = dir.path().join("key.pem");
    let output = Command::new("openssl")
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=IP:127.0.0.1",
            "-keyout",
        ])
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "could not create local test identity"
    );
    let identity = TlsIdentityCtx::init_from_paths(&cert, &key).unwrap();
    let pin = data_encoding::HEXUPPER.encode(&Sha256::digest(identity.certs[0].as_ref()));
    for media in [false, true] {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let mut target = fixture();
        target.profile.port = addr.port();
        let input = InputProbe::default();
        let display = Display(input.clicked.clone());
        let mut server = RdpServer::builder()
            .with_addr(addr)
            .with_hybrid(identity.make_acceptor().unwrap(), identity.pub_key.clone())
            .with_input_handler(input)
            .with_display_handler(display)
            .with_cliprdr_factory(Some(Box::<ClipboardFactory>::default()))
            .build();
        server.set_credentials(Some(Credentials {
            username: target.profile.username.clone(),
            password: target.password.to_string(),
            domain: None,
        }));
        let serve = async {
            let (socket, _) = listener.accept().await.unwrap();
            server.run_connection(socket).await
        };
        tokio::select! {
            result = serve => panic!("RDP fixture exited early: {result:?}"),
            () = exercise_session(target, pin.clone(), 1, true, media) => {}
        }
    }
}
