use super::*;
use tokio::io::duplex;

#[test]
fn session_labels_cannot_alias_displays_and_recovery_respects_scale() {
    assert!(!windows::belongs_to_session("desktop-foo-d0", "foo-d0"));
    assert!(windows::belongs_to_session("desktop-foo-d0", "foo"));
    let (recovered, moved) = windows::clamp_bounds_to_monitors(
        windows::WindowBounds {
            x: 1840,
            y: 0,
            width: 320,
            height: 220,
        },
        &[(0, 0, 1920, 1080, 2.0)],
        320,
        220,
    );
    assert!(moved);
    assert_eq!((recovered.width, recovered.height), (640, 440));
}
#[test]
fn detached_view_does_not_mask_loss_of_primary_channel() {
    let hub = ViewHub::new(
        Channel::new(|_| Err(std::io::Error::other("closed").into())),
        false,
    );
    hub.lock()
        .unwrap()
        .views
        .insert("detached".into(), Channel::new(|_| Ok(())));
    assert!(broadcast(&hub, vec![2]).is_err());
}

#[test]
fn pins_require_explicit_trust_and_survive_reopen() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let db = Connection::open(file.path()).unwrap();
    db.execute_batch(crate::storage::unified::SCHEMA_V14)
        .unwrap();
    let host = "direct/localhost/5900";
    assert_eq!(check_pin(&db, host, Some("A"), None), Err("VNC_TRUST"));
    assert_eq!(check_pin(&db, host, Some("B"), Some("A")), Err("VNC_TRUST"));
    check_pin(&db, host, Some("A"), Some("A")).unwrap();
    drop(db);
    let db = Connection::open(file.path()).unwrap();
    check_pin(&db, host, Some("A"), None).unwrap();
    assert_eq!(
        check_pin(&db, host, Some("B"), Some("B")),
        Err("VNC_CHANGED")
    );
    assert_eq!(check_pin(&db, host, None, None), Err("VNC_CHANGED"));
    check_pin(&db, "direct/localhost/5901", None, None).unwrap();
}

#[tokio::test]
async fn none_negotiation_obeys_version_specific_security_result() {
    for minor in [3, 7, 8] {
        let (client, mut server) = duplex(128);
        let banner = format!("RFB 003.00{minor}\n");
        server.write_all(banner.as_bytes()).await.unwrap();
        if minor == 3 {
            server.write_u32(1).await.unwrap();
        } else {
            server.write_all(&[1, 1]).await.unwrap();
        }
        if minor == 8 {
            server.write_u32(0).await.unwrap();
        }
        server.shutdown().await.unwrap();
        let mut connection = security::negotiate(Box::new(client), "host", false, false)
            .await
            .unwrap();
        connection.authenticate("").await.unwrap();
        drop(connection);
        let mut received = Vec::new();
        server.read_to_end(&mut received).await.unwrap();
        assert_eq!(&received[..12], banner.as_bytes());
        assert_eq!(
            &received[12..],
            if minor == 3 { &[1][..] } else { &[1, 1][..] }
        );
    }
}

#[tokio::test]
async fn no_silent_auth_or_encryption_downgrade() {
    for (tls, password) in [(true, false), (false, true)] {
        let (client, mut server) = duplex(128);
        server.write_all(b"RFB 003.008\n\x01\x01").await.unwrap();
        assert!(security::negotiate(Box::new(client), "host", tls, password)
            .await
            .is_err());
    }
}

#[tokio::test]
async fn hextile_rejects_subrect_outside_edge_tile() {
    let mut out = [0; 16];
    let mut input = &[14, 1, 2, 3, 0, 4, 5, 6, 0, 1, 0x11, 0][..];
    tiles::hextile(&mut input, 2, 2, &mut out).await.unwrap();
    assert_eq!(
        out,
        [1, 2, 3, 255, 1, 2, 3, 255, 1, 2, 3, 255, 4, 5, 6, 255]
    );
    let mut invalid = &[14, 1, 2, 3, 0, 4, 5, 6, 0, 1, 0x11, 0x10][..];
    assert!(tiles::hextile(&mut invalid, 2, 2, &mut out).await.is_err());
}

#[test]
fn zrle_fills_solid_tiles_and_runs_across_rows_without_crossing_columns() {
    use flate2::{Compress, Compression, FlushCompress};
    let mut compressed = Vec::with_capacity(128);
    Compress::new(Compression::fast(), true)
        .compress_vec(
            &[1, 9, 5, 1, 128, 2, 4, 6, 3],
            &mut compressed,
            FlushCompress::Sync,
        )
        .unwrap();
    let mut pixels = [0; 66 * 2 * 4];
    tiles::zrle(
        &mut flate2::Decompress::new(true),
        &compressed,
        66,
        2,
        &mut pixels,
    )
    .unwrap();
    for row in pixels.chunks_exact(66 * 4) {
        assert_eq!(row[..64 * 4], [9, 5, 1, 255].repeat(64));
        assert_eq!(row[64 * 4..], [2, 4, 6, 255].repeat(2));
    }
}

#[test]
fn zrle_decodes_continuous_stream_and_bounds_runs() {
    use flate2::{Compress, Compression, Decompress, FlushCompress};
    let mut compress = Compress::new(Compression::fast(), true);
    let mut zlib = Decompress::new(true);
    let mut decode = |input: &[u8]| {
        let mut compressed = Vec::with_capacity(512);
        compress
            .compress_vec(input, &mut compressed, FlushCompress::Sync)
            .unwrap();
        let mut pixels = [0; 16];
        tiles::zrle(&mut zlib, &compressed, 2, 2, &mut pixels).map(|_| pixels)
    };
    let pixels = [1, 2, 3, 255, 1, 2, 3, 255, 4, 5, 6, 255, 4, 5, 6, 255];
    assert_eq!(decode(&[2, 1, 2, 3, 4, 5, 6, 0, 192]).unwrap(), pixels);
    assert_eq!(decode(&[128, 1, 2, 3, 1, 4, 5, 6, 1]).unwrap(), pixels);
    assert_eq!(
        decode(&[130, 1, 2, 3, 4, 5, 6, 128, 1, 129, 1]).unwrap(),
        pixels
    );
    assert!(decode(&[128, 1, 2, 3, 4]).is_err());
    assert!(decode(&[130, 1, 2, 3, 4, 5, 6, 2]).is_err());
}

async fn first_frame(io: Stream, tls: bool, password: &str, encoding: i32) -> Stream {
    let mut connection = security::negotiate(io, "127.0.0.1", tls, !password.is_empty())
        .await
        .unwrap();
    if tls {
        assert_eq!(
            connection.fingerprint.as_deref(),
            Some(std::env::var("ANYTERM_TEST_VNC_CERT").unwrap().as_str())
        );
    }
    connection.authenticate(password).await.unwrap();
    let mut io = connection.io;
    let mut desktop = Desktop::init(&mut io, &[encoding]).await.unwrap();
    io.write_all(&request(&desktop, true)).await.unwrap();
    for _ in 0..8 {
        match io.read_u8().await.unwrap() {
            0 => {
                let (frame, resized) = desktop.update(&mut io).await.unwrap();
                if frame.len() > 1000
                    && frame[1..]
                        .chunks(4)
                        .any(|c| c.iter().any(|v| *v > 0 && *v < 255))
                {
                    return io;
                }
                io.write_all(&request(&desktop, resized)).await.unwrap();
            }
            3 => {
                io.read_exact(&mut [0; 3]).await.unwrap();
                let len = io.read_u32().await.unwrap();
                assert!(len < MAX_TEXT as u32);
                io.read_exact(&mut vec![0; len as usize]).await.unwrap();
            }
            _ => panic!("unexpected server message"),
        }
    }
    panic!("missing frame");
}

#[tokio::test]
#[ignore = "requires a local TigerVNC server with a nonempty desktop"]
async fn real_tigervnc() {
    let port: u16 = std::env::var("ANYTERM_TEST_VNC_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let password = std::env::var("ANYTERM_TEST_VNC_PASSWORD").unwrap_or_default();
    let tls = std::env::var_os("ANYTERM_TEST_VNC_CERT").is_some();
    for encoding in [0, 5, 16] {
        let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        timeout(
            CONNECT_TIMEOUT,
            first_frame(Box::new(stream), tls, &password, encoding),
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
#[ignore = "requires a local SSH fixture and loopback-only TigerVNC"]
async fn real_loopback_desktop_shares_a_live_shell() {
    use crate::{connect_authenticated, AuthArgs, ChannelMsg};
    let directory = tempfile::tempdir().unwrap();
    let ssh = connect_authenticated(
        directory.path().join("known_hosts"),
        AuthArgs {
            host: "127.0.0.1".into(),
            port: std::env::var("ANYTERM_TEST_SSH_PORT")
                .unwrap()
                .parse()
                .unwrap(),
            username: "anytermtest".into(),
        },
        None,
        async { Ok(std::env::var("ANYTERM_TEST_SSH_PASSWORD").unwrap().into()) },
    )
    .await
    .unwrap();
    let mut shell = ssh.channel_open_session().await.unwrap();
    shell
        .request_pty(true, "dumb", 80, 24, 0, 0, &[])
        .await
        .unwrap();
    assert!(matches!(shell.wait().await, Some(ChannelMsg::Success)));
    shell.request_shell(true).await.unwrap();
    let port = std::env::var("ANYTERM_TEST_VNC_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let channel = ssh
        .channel_open_direct_tcpip("127.0.0.1", port, "127.0.0.1", 0)
        .await
        .unwrap();
    let password = std::env::var("ANYTERM_TEST_VNC_PASSWORD").unwrap();
    let _desktop = timeout(
        CONNECT_TIMEOUT,
        first_frame(Box::new(channel.into_stream()), false, &password, 16),
    )
    .await
    .unwrap();
    shell.data(&b"echo desktop-$((6*7))\r"[..]).await.unwrap();
    timeout(CONNECT_TIMEOUT, async {
        let mut output = Vec::new();
        while let Some(message) = shell.wait().await {
            if let ChannelMsg::Data { data } = message {
                output.extend_from_slice(&data);
                if String::from_utf8_lossy(&output).contains("desktop-42") {
                    return;
                }
            }
        }
        panic!("shell disconnected");
    })
    .await
    .unwrap();
}

#[test]
fn desktop_requests_keep_ssh_and_password_references() {
    let target: Target = serde_json::from_value(serde_json::json!({
        "id":"test", "name":"Remote", "protocol":"rdp", "host":"127.0.0.1", "port":3389,
        "username":"user", "resolution":"1600x900", "tls":true,
        "sshHostId":"host", "sshSession":"session", "keychainId":"key", "password":""
    }))
    .unwrap();
    assert_eq!(target.ssh_session.as_deref(), Some("session"));
    assert_eq!(target.profile.ssh_host_id.as_deref(), Some("host"));
    assert_eq!(target.profile.keychain_id.as_deref(), Some("key"));
    let mut profile = target.profile;
    profile.validate().unwrap();
    profile.host = "external.example".into();
    assert!(profile.validate().is_err());
    profile.ssh_host_id = None;
    profile.tls = false;
    assert!(profile.validate().is_err());
}

#[tokio::test]
#[ignore = "requires a disposable TigerVNC display with the keyboard and clipboard fixture"]
async fn real_desktop_interaction() {
    let port: u16 = std::env::var("ANYTERM_TEST_VNC_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let observer = rtt::observe(&stream);
    let seconds = std::env::var("ANYTERM_TEST_DESKTOP_SECONDS")
        .map(|value| value.parse::<u32>().unwrap())
        .unwrap_or(1);
    let mut connection = security::negotiate(Box::new(stream), "127.0.0.1", false, false)
        .await
        .unwrap();
    connection.authenticate("").await.unwrap();
    let desktop = Desktop::init(&mut connection.io, ENCODINGS).await.unwrap();
    let (frames, mut rx) = mpsc::unbounded_channel();
    let output = Channel::new(move |body| {
        if let tauri::ipc::InvokeResponseBody::Raw(bytes) = body {
            frames.send(bytes).unwrap();
        }
        Ok(())
    });
    let ack = Arc::new(Notify::new());
    let (tx, input) = mpsc::channel(4);
    let views = ViewHub::new(output, false);
    let view_only = Arc::new(AtomicBool::new(false));
    let drive = run(
        connection.io,
        desktop,
        None,
        views,
        view_only,
        ack.clone(),
        tx.clone(),
        input,
        observer,
    );
    let verify = async {
        assert_eq!(rx.recv().await.unwrap()[0], 1);
        let mut sent = false;
        let mut received = false;
        let mut resized = false;
        let mut refreshed = false;
        let mut samples = 0;
        let mut started = false;
        let mut resumed = false;
        while !(received && refreshed) {
            let packet = rx.recv().await.unwrap();
            if packet[0] == 10 {
                let state: serde_json::Value = serde_json::from_slice(&packet[1..]).unwrap();
                if state["viewOnly"] == true {
                    tx.send(vec![Input::ViewOnly { enabled: false }])
                        .await
                        .unwrap();
                } else if started {
                    resumed = true;
                    tx.send(vec![Input::RefreshFrame]).await.unwrap();
                }
                continue;
            }
            ack.notify_one();
            if packet[0] == 9 {
                let stats: serde_json::Value = serde_json::from_slice(&packet[1..]).unwrap();
                assert!(stats["bytesPerSec"].is_number() && stats["fps"].is_number());
                #[cfg(target_os = "linux")]
                assert!(stats["latencyMs"].as_u64().is_some_and(|rtt| rtt > 0));
                samples += 1;
                if samples >= seconds && !started {
                    started = true;
                    tx.send(vec![Input::ViewOnly { enabled: true }])
                        .await
                        .unwrap();
                }
            } else if resumed && !sent && packet[0] == 0 && packet.len() > 1000 {
                let mut events = vec![
                    Input::Sharing { enabled: true },
                    Input::Clipboard {
                        text: "from-client".into(),
                    },
                    Input::Pointer {
                        mask: 1,
                        x: 75,
                        y: 75,
                    },
                    Input::Pointer {
                        mask: 0,
                        x: 75,
                        y: 75,
                    },
                ];
                for keysym in [97, 98, 99, 0xff0d] {
                    for down in [true, false] {
                        events.push(Input::Key {
                            keysym,
                            down,
                            scan: None,
                        });
                    }
                }
                tx.send(events).await.unwrap();
                sent = true;
            } else if packet == b"\x02from-server" {
                received = true;
            } else if packet.starts_with(&[0, 2]) && packet[6..10] == [4, 0, 3, 0] {
                resized = true;
            } else if resized && packet[0] == 0 && packet.len() > 1000 {
                refreshed = true;
            }
        }
    };
    tokio::select! {
        result = drive => panic!("session closed early {result:?}"),
        result = timeout(Duration::from_secs(u64::from(seconds) + 15), verify) => result.unwrap()
    }
}

#[test]
fn view_only_blocks_remote_input_clipboard_files_and_mic_while_allowing_control_events() {
    assert!(Input::Key {
        down: true,
        keysym: 97,
        scan: Some(30),
    }
    .blocked_in_view_only());
    assert!(Input::Pointer {
        mask: 1,
        x: 10,
        y: 10,
    }
    .blocked_in_view_only());
    assert!(Input::Clipboard {
        text: "secret".into(),
    }
    .blocked_in_view_only());
    assert!(Input::ReceiveFiles.blocked_in_view_only());
    assert!(Input::Microphone { enabled: true }.blocked_in_view_only());
    assert!(Input::Sharing { enabled: true }.blocked_in_view_only());

    // Control & teardown events remain permitted in view-only mode.
    assert!(!Input::Ack.blocked_in_view_only());
    assert!(!Input::Active { enabled: false }.blocked_in_view_only());
    assert!(!Input::CancelTransfer.blocked_in_view_only());
    assert!(!Input::Microphone { enabled: false }.blocked_in_view_only());
    assert!(!Input::Sharing { enabled: false }.blocked_in_view_only());
    assert!(!Input::ViewOnly { enabled: false }.blocked_in_view_only());
    // The public input path must never accept the internal mode switch.
    assert!(serde_json::from_str::<Input>(r#"{"kind":"viewOnly","enabled":false}"#).is_err());
}

#[test]
fn rdp_termination_distinguishes_local_takeover_server_ended_and_revoked_permission() {
    use ironrdp::session::GracefulDisconnectReason;

    assert_eq!(
        rdp::classify_termination(&GracefulDisconnectReason::ServerInitiated, Some(0x1c)).reason,
        TerminationReason::PermissionRevoked
    );
    let takeover = rdp::classify_termination(
        &GracefulDisconnectReason::Other("replaced".into()),
        Some(0x0000_0005),
    );
    assert_eq!(takeover.reason, TerminationReason::LocalTakeover);
    assert!(!takeover.retryable);

    let server = rdp::classify_termination(
        &GracefulDisconnectReason::ServerInitiated,
        Some(0x0000_000C),
    );
    assert_eq!(server.reason, TerminationReason::ServerEnded);
    assert!(!server.retryable);

    let revoked = rdp::classify_termination(
        &GracefulDisconnectReason::Other("denied".into()),
        Some(0x0000_0009),
    );
    assert_eq!(revoked.reason, TerminationReason::PermissionRevoked);
    assert!(!revoked.retryable);

    let user = rdp::classify_termination(&GracefulDisconnectReason::UserInitiated, None);
    assert_eq!(user.reason, TerminationReason::UserDisconnect);
    assert!(!user.retryable);
}

#[test]
fn detached_views_receive_the_protocol_and_security_of_the_live_session() {
    assert_eq!(
        windows::window_path("screen&1", WindowMode::Window, Protocol::Rdp, "sshTls", Some(2)),
        "index.html?session=screen%261&mode=window&protocol=rdp&security=sshTls&display=2#/desktop-window"
    );
    assert_eq!(
        windows::window_path("studio", WindowMode::Mini, Protocol::Vnc, "rsa", None),
        "index.html?session=studio&mode=mini&protocol=vnc&security=rsa#/desktop-window"
    );
}

#[test]
fn window_bounds_recover_onto_primary_monitor_when_external_display_disappears() {
    let primary_only = vec![(0, 0, 1920, 1080, 1.0)];
    let visible = WindowBounds {
        x: 100,
        y: 100,
        width: 800,
        height: 600,
    };
    let (kept, moved) = windows::clamp_bounds_to_monitors(visible, &primary_only, 320, 220);
    assert!(!moved);
    assert_eq!(kept.x, 100);

    // Window was on a secondary monitor at x=2560 that was unplugged.
    let offscreen = WindowBounds {
        x: 2600,
        y: 120,
        width: 900,
        height: 600,
    };
    let (recovered, moved) = windows::clamp_bounds_to_monitors(offscreen, &primary_only, 320, 220);
    assert!(moved);
    assert!(recovered.x >= 0 && recovered.x + recovered.width as i32 <= 1920);
    assert!(recovered.y >= 0 && recovered.y + recovered.height as i32 <= 1080);
}

#[test]
fn diagnostics_tracker_marks_unavailable_latency_explicitly() {
    let mut tracker = DiagnosticsTracker::new();
    tracker.window_start = std::time::Instant::now() - Duration::from_secs(2);
    tracker.record_bytes(2048);
    let stats = tracker.sample(None);
    assert_eq!(stats.latency_ms, None);
    assert!(stats.bytes_per_sec.is_some());
    assert!(stats.fps.is_some());

    tracker.record_frame();
    tracker.window_start = std::time::Instant::now() - Duration::from_secs(2);
    let measured = tracker.sample(None);
    assert_eq!(measured.latency_ms, None);
    assert_eq!(measured.bytes_per_sec, Some(0));
    assert_eq!(measured.fps, Some(0.5));
}

#[test]
fn ssh_disconnect_terminates_only_dependent_tunneled_desktops() {
    let sessions = Sessions::default();
    let (tx1, _rx1) = mpsc::channel(4);
    let (tx2, _rx2) = mpsc::channel(4);
    let (c1, mut r1) = oneshot::channel();
    let (c2, mut r2) = oneshot::channel();
    let noop_channel = || Channel::new(|_| Ok(()));
    {
        let mut map = sessions.0.lock().unwrap();
        map.insert(
            "desk-tunneled".into(),
            Session {
                protocol: Protocol::Rdp,
                security: "sshTls",
                connection_id: "conn-rdp".into(),
                ssh_session: Some("ssh-1".into()),
                view_only: Arc::new(AtomicBool::new(false)),
                views: ViewHub::new(noop_channel(), false),
                tx: tx1,
                ack: Arc::new(Notify::new()),
                cancel: Some(c1),
            },
        );
        map.insert(
            "desk-direct".into(),
            Session {
                protocol: Protocol::Vnc,
                security: "tls",
                connection_id: "conn-vnc".into(),
                ssh_session: None,
                view_only: Arc::new(AtomicBool::new(true)),
                views: ViewHub::new(noop_channel(), true),
                tx: tx2,
                ack: Arc::new(Notify::new()),
                cancel: Some(c2),
            },
        );
    }
    let deps = sessions.dependents_of_ssh("ssh-1");
    assert_eq!(deps.len(), 1);
    let closed = sessions.disconnect_by_ssh_session("ssh-1");
    assert_eq!(closed, vec!["desk-tunneled"]);
    assert_eq!(r1.try_recv().unwrap(), TerminationReason::TunnelLost);
    assert!(r2.try_recv().is_err());
}

#[tokio::test]
async fn vnc_live_mode_releases_input_and_keeps_the_same_connection() {
    let (client, mut peer) = duplex(1024);
    let mut stream: Stream = Box::new(client);
    peer.write_all(&[0, 64, 0, 48]).await.unwrap();
    peer.write_all(&[0; 20]).await.unwrap();
    let desktop = Desktop::init(&mut stream, &[]).await.unwrap();
    peer.read_exact(&mut [0; 32]).await.unwrap();

    let sessions = Sessions::default();
    let (tx, input) = mpsc::channel(8);
    let ack = Arc::new(Notify::new());
    let locked = Arc::new(AtomicBool::new(false));
    let (packets, mut rx) = mpsc::unbounded_channel();
    let views = ViewHub::new(
        Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Raw(bytes) = body {
                packets.send(bytes).unwrap();
            }
            Ok(())
        }),
        false,
    );
    sessions.0.lock().unwrap().insert(
        "test".into(),
        Session {
            protocol: Protocol::Vnc,
            security: "plain",
            connection_id: String::new(),
            ssh_session: None,
            view_only: locked.clone(),
            views: views.clone(),
            tx: tx.clone(),
            ack: ack.clone(),
            cancel: None,
        },
    );
    let drive = run(
        stream,
        desktop,
        None,
        views,
        locked,
        ack.clone(),
        tx.clone(),
        input,
        None,
    );
    let check = async {
        assert_eq!(rx.recv().await.unwrap()[0], 1);
        assert_eq!(rx.recv().await.unwrap()[0], 10);
        peer.read_exact(&mut [0; 10]).await.unwrap();
        let key = |down| Input::Key {
            down,
            keysym: 0xffe3,
            scan: None,
        };
        let pointer = |mask| Input::Pointer { mask, x: 12, y: 14 };
        tx.send(vec![key(true), pointer(1)]).await.unwrap();
        let mut pressed = [0; 14];
        peer.read_exact(&mut pressed).await.unwrap();
        assert_eq!(pressed, [4, 1, 0, 0, 0, 0, 255, 227, 5, 1, 0, 12, 0, 14]);
        set_view_only(&sessions, "test", true).await.unwrap();
        assert_eq!(rx.recv().await.unwrap(), b"\x0a{\"viewOnly\":true}");
        let mut released = [0; 14];
        peer.read_exact(&mut released).await.unwrap();
        assert_eq!(released, [4, 0, 0, 0, 0, 0, 255, 227, 5, 0, 0, 12, 0, 14]);

        // Input racing the mode change is discarded, but frame requests still work.
        tx.send(vec![pointer(1), key(true), Input::RefreshFrame])
            .await
            .unwrap();
        let mut request = [0; 10];
        peer.read_exact(&mut request).await.unwrap();
        assert_eq!(request, [3, 0, 0, 0, 0, 0, 0, 64, 0, 48]);
        set_view_only(&sessions, "test", false).await.unwrap();
        assert_eq!(rx.recv().await.unwrap(), b"\x0a{\"viewOnly\":false}");

        // An idle screen still needs measurements. Never use the idle time as network RTT.
        let stats = rx.recv().await.unwrap();
        assert_eq!(stats[0], 9);
        let json: serde_json::Value = serde_json::from_slice(&stats[1..]).unwrap();
        assert!(json["latencyMs"].is_null());
        assert_eq!(json["fps"], 0.0);
        ack.notify_one();
        tx.send(vec![pointer(1), pointer(0)]).await.unwrap();
        let mut clicked = [0; 12];
        peer.read_exact(&mut clicked).await.unwrap();
        assert_eq!(clicked, [5, 1, 0, 12, 0, 14, 5, 0, 0, 12, 0, 14]);

        // The next request overlaps rendering. A second update must not overtake
        // the first one when the consumer is slow.
        let pixel = [
            0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 23, 42, 55, 0,
        ];
        peer.write_all(&pixel).await.unwrap();
        assert_eq!(rx.recv().await.unwrap()[0], 0);
        peer.read_exact(&mut request).await.unwrap();
        assert_eq!(request, [3, 1, 0, 0, 0, 0, 0, 64, 0, 48]);
        peer.write_all(&pixel).await.unwrap();
        assert!(timeout(Duration::from_millis(20), rx.recv()).await.is_err());
        ack.notify_one();
        assert_eq!(rx.recv().await.unwrap()[0], 0);
        ack.notify_one();
    };
    tokio::select! {
        result = drive => panic!("VNC connection dropped during mode change: {result:?}"),
        result = timeout(Duration::from_secs(4), check) => result.unwrap(),
    }
}

#[test]
fn late_window_replays_resized_canvas_and_receives_one_disconnect() {
    let (primary, primary_rx) = std::sync::mpsc::channel();
    let (secondary, secondary_rx) = std::sync::mpsc::channel();
    let capture = |tx: std::sync::mpsc::Sender<Vec<u8>>| {
        Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Raw(bytes) = body {
                tx.send(bytes).unwrap();
            }
            Ok(())
        })
    };
    let hub = ViewHub::new(capture(primary), true);
    let eof = || Error::from(std::io::ErrorKind::UnexpectedEof);
    assert_eq!(
        report_driver_error(&hub, eof()).kind(),
        std::io::ErrorKind::UnexpectedEof
    );
    assert!(primary_rx.try_recv().is_err());
    broadcast(&hub, vec![1, 5, 0, 3, 32, 65, 66]).unwrap();
    broadcast(&hub, vec![5, 91, 93]).unwrap();
    broadcast(&hub, vec![6, 123, 125]).unwrap();
    broadcast_resize(&hub, vec![0, 2, 0, 0, 0, 0, 4, 0, 3, 0], 1024, 768).unwrap();
    hub.lock()
        .unwrap()
        .attach("extra".into(), capture(secondary))
        .unwrap();
    assert_eq!(secondary_rx.try_recv().unwrap(), [1, 4, 0, 3, 0, 65, 66]);
    assert_eq!(secondary_rx.try_recv().unwrap(), [6, 123, 125]);
    assert_eq!(secondary_rx.try_recv().unwrap(), b"\x0a{\"viewOnly\":true}");
    assert!(secondary_rx.try_recv().is_err());
    assert_eq!(
        report_driver_error(&hub, eof()).to_string(),
        "DESKTOP_TERMINATED:networkLoss"
    );
    let _ = report_driver_error(&hub, eof());
    let end = secondary_rx.try_recv().unwrap();
    assert_eq!(end[0], 8);
    let reason: serde_json::Value = serde_json::from_slice(&end[1..]).unwrap();
    assert_eq!(reason["reason"], "networkLoss");
    assert_eq!(reason["retryable"], true);
    assert_eq!(
        primary_rx
            .try_iter()
            .filter(|data| data[0] == 8)
            .collect::<Vec<_>>(),
        [end]
    );
    assert!(secondary_rx.try_recv().is_err());
}

#[test]
fn protocol_errors_reach_the_setup_form_without_an_earlier_generic_disconnect() {
    let (tx, rx) = std::sync::mpsc::channel();
    let hub = ViewHub::new(
        Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Raw(bytes) = body {
                tx.send(bytes[0]).unwrap();
            }
            Ok(())
        }),
        false,
    );
    broadcast(&hub, vec![1, 5, 0, 3, 32]).unwrap();
    assert_eq!(rx.try_recv().unwrap(), 1);
    let (other, received) = std::sync::mpsc::channel();
    hub.lock()
        .unwrap()
        .attach(
            "window".into(),
            Channel::new(move |body| {
                if let tauri::ipc::InvokeResponseBody::Raw(bytes) = body {
                    other.send(bytes[0]).unwrap();
                }
                Ok(())
            }),
        )
        .unwrap();
    let error = report_driver_error(&hub, Error::other("VNC_SIZE"));
    assert_eq!(error.to_string(), "VNC_SIZE");
    assert!(rx.try_recv().is_err());
    assert_eq!(received.try_iter().collect::<Vec<_>>(), [1, 10, 8]);
    assert!(hub.lock().unwrap().ended);
}

#[test]
fn desktop_window_actions_are_bound_to_their_own_session() {
    for label in ["desktop-one", "desktop-one-d0", "desktop-one-d12"] {
        assert!(windows::belongs_to_session(label, "one"));
    }
    for label in [
        "main",
        "desktop-two",
        "desktop-onemore",
        "desktop-one-d",
        "desktop-one-d1-other",
    ] {
        assert!(!windows::belongs_to_session(label, "one"));
    }
}
