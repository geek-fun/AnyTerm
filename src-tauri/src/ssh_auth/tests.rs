use super::*;
use data_studio_agent::net::russh;
use russh::{
    keys::{key::safe_rng, ssh_key::LineEnding},
    server::{self, Auth, Response, Server, VerifiedPublicKey},
    MethodKind, MethodSet,
};
use std::borrow::Cow;

const OTP_SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

#[derive(Clone)]
enum Fixture {
    Key(PublicKey),
    Keyboard { extra_round: bool },
}

impl Server for Fixture {
    type Handler = Self;

    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        self.clone()
    }
}

impl server::Handler for Fixture {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        Ok(
            if user == "operator"
                && matches!(self, Self::Key(authorized) if authorized == key.public_key)
            {
                Auth::Accept
            } else {
                Auth::reject()
            },
        )
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        if user != "operator" || !matches!(self, Self::Keyboard { .. }) {
            return Ok(Auth::reject());
        }
        let Some(mut response) = response else {
            return Ok(Auth::Partial {
                name: Cow::Borrowed("Two-factor sign-in"),
                instructions: Cow::Borrowed("Enter both values."),
                prompts: Cow::Owned(vec![
                    (Cow::Borrowed("Password:"), false),
                    (Cow::Borrowed("Verification code:"), false),
                ]),
            });
        };
        let first = response.next();
        let totp = crate::otp::current(OTP_SEED, None).unwrap();
        if first.as_deref() == Some(b"fixture password")
            && response.next().as_deref() == Some(totp.as_bytes())
            && response.next().is_none()
        {
            *self = Self::Keyboard { extra_round: true };
            return Ok(Auth::Partial {
                name: Cow::Borrowed("Device"),
                instructions: Cow::Borrowed("Name this session."),
                prompts: Cow::Owned(vec![(Cow::Borrowed("Device name:"), true)]),
            });
        }
        Ok(
            if matches!(self, Self::Keyboard { extra_round: true })
                && first.as_deref() == Some(b"desktop")
                && response.next().is_none()
            {
                Auth::Accept
            } else {
                Auth::reject()
            },
        )
    }
}

async fn connect(mut fixture: Fixture) -> (tempfile::TempDir, Handle<crate::ForwardingHandler>) {
    let mut methods = MethodSet::empty();
    methods.push(match fixture {
        Fixture::Key(_) => MethodKind::PublicKey,
        Fixture::Keyboard { .. } => MethodKind::KeyboardInteractive,
    });
    let config = Arc::new(server::Config {
        keys: vec![PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).unwrap()],
        auth_rejection_time: Duration::ZERO,
        methods,
        ..Default::default()
    });
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { fixture.run_on_socket(config, &listener).await });
    let directory = tempfile::tempdir().unwrap();
    let handle = crate::connect_transport(
        directory.path().join("known_hosts"),
        "127.0.0.1",
        port,
        None,
    )
    .await
    .unwrap();
    (directory, handle)
}

#[tokio::test]
async fn authenticates_with_an_encrypted_openssh_file_and_retries_in_the_same_attempt() {
    let key = PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).unwrap();
    let (dir, mut handle) = connect(Fixture::Key(key.public_key().clone())).await;
    let file = dir.path().join("fixture_key");
    let encrypted = key.encrypt(&mut safe_rng(), b"correct").unwrap();
    std::fs::write(
        &file,
        encrypted.to_openssh(LineEnding::LF).unwrap().as_bytes(),
    )
    .unwrap();
    drop(key);

    let pending = Pending::default();
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let send = |challenge: Challenge| {
        let round = calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        assert!(
            matches!(challenge.kind, ChallengeKind::Passphrase { retry } if retry == (round > 0))
        );
        pending.respond(
            challenge.id,
            Some(Answer {
                values: vec![if round == 0 { "wrong" } else { "correct" }
                    .to_owned()
                    .into()],
                otp_index: None,
            }),
        )
    };
    let prompts = Prompts {
        target: "test fixture",
        pending: &pending,
        send: &send,
    };
    let material = read_key_file(file).await.unwrap();
    let key = unlock_key(material, None, &prompts).await.unwrap();
    public_key_auth(&mut handle, "operator", key).await.unwrap();
    assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 2);
    assert!(pending.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn authenticates_with_an_encrypted_pem_file_and_saved_passphrase() {
    let key = PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).unwrap();
    let (dir, mut handle) = connect(Fixture::Key(key.public_key().clone())).await;
    let file = dir.path().join("fixture.pem");
    let encrypted = std::fs::File::create(&file).unwrap();
    russh::keys::encode_pkcs8_pem_encrypted(&key, b"correct", 16, encrypted).unwrap();
    drop(key);
    let pending = Pending::default();
    let prompts = Prompts {
        target: "test fixture",
        pending: &pending,
        send: &|_| panic!("the saved passphrase should unlock the PEM key"),
    };
    let material = read_key_file(file).await.unwrap();
    let key = unlock_key(material, Some("correct".to_owned().into()), &prompts)
        .await
        .unwrap();
    public_key_auth(&mut handle, "operator", key).await.unwrap();
}

#[tokio::test]
async fn sends_password_and_totp_in_one_round_and_honors_echo_in_the_next_round() {
    let (_dir, mut handle) = connect(Fixture::Keyboard { extra_round: false }).await;
    let pending = Pending::default();
    let send = |challenge: Challenge| {
        let ChallengeKind::KeyboardInteractive {
            name,
            prompts,
            otp_available,
            ..
        } = challenge.kind
        else {
            panic!("expected keyboard-interactive")
        };
        let answer = if name == "Two-factor sign-in" {
            assert_eq!(prompts.len(), 2);
            assert!(otp_available && prompts.iter().all(|prompt| !prompt.echo));
            assert_eq!(prompts[1].label, "Verification code:");
            Answer {
                values: vec!["fixture password".to_owned().into(), String::new().into()],
                otp_index: Some(1),
            }
        } else {
            assert_eq!(prompts.len(), 1);
            assert!(prompts[0].echo && !otp_available);
            Answer {
                values: vec!["desktop".to_owned().into()],
                otp_index: None,
            }
        };
        pending.respond(challenge.id, Some(answer))?;
        assert_eq!(pending.respond(challenge.id, None), Err(EXPIRED.into()));
        Ok(())
    };
    let prompts = Prompts {
        target: "test fixture",
        pending: &pending,
        send: &send,
    };
    keyboard_interactive(
        &mut handle,
        "operator",
        &prompts,
        true,
        |use_otp| async move { Ok(use_otp.then(|| crate::otp::current(OTP_SEED, None).unwrap())) },
    )
    .await
    .unwrap();
    assert!(pending.0.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "requires the OpenSSH ssh-agent and ssh-add executables"]
async fn authenticates_through_a_running_openssh_agent() {
    use std::process::Stdio;

    let key = PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).unwrap();
    let (dir, mut handle) = connect(Fixture::Key(key.public_key().clone())).await;
    let fingerprint = fingerprint(key.public_key());
    let agent_dir = tempfile::tempdir_in("/tmp").unwrap();
    let socket = agent_dir.path().join("agent");
    let mut agent = tokio::process::Command::new("ssh-agent")
        .arg("-D")
        .arg("-a")
        .arg(&socket)
        .stdout(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        while !socket.exists() {
            if let Some(status) = agent.try_wait().unwrap() {
                panic!("ssh-agent exited: {status}");
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    // Set up the external agent using OpenSSH and remove the fixture key before connecting.
    let file = dir.path().join("fixture_agent_key");
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .unwrap()
        .write_all(key.to_openssh(LineEnding::LF).unwrap().as_bytes())
        .unwrap();
    drop(key);
    let added = tokio::process::Command::new("ssh-add")
        .env("SSH_AUTH_SOCK", &socket)
        .arg(&file)
        .output()
        .await
        .unwrap();
    assert!(
        added.status.success(),
        "{}",
        String::from_utf8_lossy(&added.stderr)
    );
    std::fs::remove_file(file).unwrap();

    let socket = socket.to_str();
    let keys = ssh_agent_identities(socket.map(str::to_owned))
        .await
        .unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].fingerprint, fingerprint);
    agent_auth(&mut handle, "operator", socket, Some(&fingerprint))
        .await
        .unwrap();
    agent.kill().await.unwrap();
}
