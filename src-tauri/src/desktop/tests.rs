use super::*;
use tokio::io::duplex;

#[test]
fn pins_require_explicit_trust_and_survive_reopen() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let db = Connection::open(file.path()).unwrap();
    db.execute_batch(crate::storage::DESKTOP_SCHEMA).unwrap();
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
    let drive = run(
        connection.io,
        desktop,
        None,
        output,
        ack.clone(),
        tx.clone(),
        input,
    );
    let verify = async {
        assert_eq!(rx.recv().await.unwrap()[0], 1);
        let mut sent = false;
        let mut received = false;
        let mut resized = false;
        let mut refreshed = false;
        while !(received && refreshed) {
            let packet = rx.recv().await.unwrap();
            ack.notify_one();
            if !sent && packet[0] == 0 && packet.len() > 1000 {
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
        result = timeout(std::time::Duration::from_secs(15),verify) => result.unwrap()
    }
}
