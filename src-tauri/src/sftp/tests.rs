use super::*;
use crate::{endpoint, ssh_auth, ForwardingHandler};
use data_studio_agent::net::{
    auth::AuthProvider,
    known_hosts::KnownHosts,
    route::{Endpoint, Route},
    NetError,
};
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::fs;

struct FixtureAuth;

#[async_trait::async_trait]
impl AuthProvider for FixtureAuth {
    async fn authenticate(
        &self,
        _: usize,
        _: &Endpoint,
        handle: &mut russh::client::Handle<ForwardingHandler>,
    ) -> Result<(), NetError> {
        let password = std::env::var("ANYTERM_SFTP_TEST_PASSWORD")
            .map_err(|error| NetError::Authentication(error.to_string()))?;
        ssh_auth::password(handle, "fixture", password.into())
            .await
            .map_err(NetError::Authentication)
    }
}

#[tokio::test]
#[ignore = "requires a local SSH server with an OpenSSH SFTP subsystem"]
async fn real_sftp_resumes_atomic_copies_and_preserves_editor_permissions() {
    let port = std::env::var("ANYTERM_SFTP_TEST_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let remote = std::env::var("ANYTERM_SFTP_TEST_DIRECTORY").unwrap();
    let local = tempfile::tempdir().unwrap();
    let route = Route {
        proxy: None,
        hops: vec![endpoint("127.0.0.1", port, "fixture".into(), "password")],
    };
    let chain = SshChain::connect(
        &route,
        Arc::new(KnownHosts::new(local.path().join("known_hosts"))),
        &FixtureAuth,
        None,
    )
    .await
    .unwrap();
    let transport = Arc::new(Transport(Arc::new(chain)));
    // OpenSSH may adjust its channel window before confirming the shell request.
    let (mut read, shell) = transport
        .0
        .session()
        .channel_open_session()
        .await
        .unwrap()
        .split();
    let events = tauri::ipc::Channel::new(|_| Ok(()));
    let output = crate::terminal_context::Output::default();
    shell
        .request_pty(true, "xterm", 80, 24, 0, 0, &[])
        .await
        .unwrap();
    crate::expect_reply(&mut read, "pty", &events, &output)
        .await
        .unwrap();
    shell.request_shell(true).await.unwrap();
    crate::expect_reply(&mut read, "shell", &events, &output)
        .await
        .unwrap();
    let host = Host {
        id: "fixture".into(),
        label: "fixture".into(),
        transport: transport.clone(),
    };
    let sftp = connect(&host).await.unwrap();
    let prefix = format!("{remote}/{}", uuid::Uuid::new_v4());
    sftp.create_dir(prefix.as_str()).await.unwrap();
    let path = format!("{prefix}/example.bin");
    sftp.write(path.as_str(), b"previous remote version")
        .await
        .unwrap();

    let source = local.path().join("source");
    let data: Vec<_> = (0..112 * 1024 * 1024).map(|i| (i % 253) as u8).collect();
    fs::write(&source, &data).await.unwrap();
    // Pause the upload after its initial stat and create the destination on
    // another channel. Even a server supporting POSIX rename must preserve it.
    let concurrent = format!("{prefix}/concurrent.bin");
    let job = uuid::Uuid::new_v4();
    let started = tokio::sync::Notify::new();
    let small = local.path().join("small");
    fs::write(&small, b"incoming data").await.unwrap();
    let pending = copy::upload(
        &host,
        &small,
        &concurrent,
        job,
        None,
        || false,
        |_, _| started.notify_one(),
    );
    tokio::pin!(pending);
    tokio::select! {
        () = started.notified() => {}
        result = &mut pending => panic!("unexpected upload completion: {result:?}"),
    }
    sftp.write(concurrent.as_str(), b"other writer")
        .await
        .unwrap();
    assert_eq!(pending.await.unwrap_err(), "SFTP_DESTINATION_CHANGED");
    assert_eq!(
        sftp.read(concurrent.as_str()).await.unwrap(),
        b"other writer"
    );
    assert_eq!(
        copy::upload(&host, &small, &concurrent, job, None, || false, |_, _| {})
            .await
            .unwrap_err(),
        "SFTP_DESTINATION_CHANGED"
    );
    assert_eq!(
        sftp.read(concurrent.as_str()).await.unwrap(),
        b"other writer"
    );
    sftp.remove_file(concurrent.as_str()).await.unwrap();
    sftp.remove_file(copy::remote_stage(&concurrent, job).unwrap())
        .await
        .unwrap();

    let transferred = AtomicU64::new(0);
    let cutoff = 3 * 1024 * 1024;
    let record = |bytes, total| {
        assert_eq!(total, data.len() as u64);
        transferred.store(bytes, Ordering::Relaxed);
    };
    let checked = || transferred.load(Ordering::Relaxed) >= cutoff;
    let upload = uuid::Uuid::new_v4();
    let expected = copy::upload_destination(&sftp, &path).await.unwrap();
    let result = copy::upload(&host, &source, &path, upload, expected, checked, record).await;
    assert_eq!(result.unwrap_err(), "SFTP_PAUSED");
    assert_eq!(
        sftp.read(path.as_str()).await.unwrap(),
        b"previous remote version"
    );

    let resumed_at = AtomicU64::new(0);
    let resume = |bytes, total| {
        let _ = resumed_at.compare_exchange(0, bytes, Ordering::Relaxed, Ordering::Relaxed);
        record(bytes, total);
    };
    // The transport lease held by the operation outlives the original PTY.
    shell.close().await.unwrap();
    drop(shell);
    drop(read);
    drop(transport);
    copy::upload(&host, &source, &path, upload, expected, || false, resume)
        .await
        .unwrap();
    assert_eq!(resumed_at.load(Ordering::Relaxed), cutoff);
    assert_eq!(transferred.load(Ordering::Relaxed), data.len() as u64);

    let target = local.path().join("target");
    fs::write(&target, b"previous local version").await.unwrap();
    let download = uuid::Uuid::new_v4();
    let result = copy::download(&host, &path, &target, download, checked, record).await;
    assert_eq!(result.unwrap_err(), "SFTP_PAUSED");
    assert_eq!(fs::read(&target).await.unwrap(), b"previous local version");
    resumed_at.store(0, Ordering::Relaxed);
    copy::download(&host, &path, &target, download, || false, resume)
        .await
        .unwrap();
    assert_eq!(resumed_at.load(Ordering::Relaxed), cutoff);
    assert_eq!(fs::read(&target).await.unwrap(), data);

    let document = format!("{prefix}/example.txt");
    sftp.write(document.as_str(), b"first").await.unwrap();
    sftp.set_metadata(
        document.as_str(),
        FileAttributes {
            permissions: Some(0o640),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let original = copy::read_document(&host, &document).await.unwrap();
    assert_eq!(original.text, "first");
    let saved = copy::save_document(&host, &document, "second".into(), original.revision)
        .await
        .unwrap();
    assert_eq!(
        copy::read_document(&host, &document)
            .await
            .unwrap()
            .revision,
        saved.revision
    );
    assert_eq!(sftp.read(document.as_str()).await.unwrap(), b"second");
    assert_eq!(
        sftp.metadata(document.as_str())
            .await
            .unwrap()
            .permissions
            .unwrap()
            & 0o7777,
        0o640
    );
    let renamed = format!("{prefix}/renamed.txt");
    sftp.rename(document.as_str(), renamed.as_str())
        .await
        .unwrap();
    let names: Vec<_> = sftp
        .read_dir(prefix.as_str())
        .await
        .unwrap()
        .map(|entry| entry.file_name())
        .collect();
    assert!(names.contains(&"renamed.txt".to_string()));
    assert!(names.contains(&"example.bin".to_string()));
    sftp.remove_file(renamed.as_str()).await.unwrap();
    sftp.remove_file(path.as_str()).await.unwrap();
    sftp.remove_dir(prefix.as_str()).await.unwrap();
}

#[test]
fn assistant_writes_validate_the_exact_preview_payload() {
    use serde_json::json;
    for invalid in [
        json!({"path":"/example"}),
        json!({"path":" /example","content":""}),
        json!({"path":"/example","content":"x","revision":""}),
        json!({"path":"/example","content":"a".repeat(65537)}),
        json!({"path":"/example","content":"a\0b"}),
    ] {
        assert!(FileWrite::parse(&invalid).is_err());
    }
    let args = json!({"path":"/example","content":"","revision":"expected"});
    assert_eq!(
        serde_json::to_value(FileWrite::parse(&args).unwrap()).unwrap(),
        args
    );
}

#[tokio::test]
#[ignore = "requires a local SSH server with an OpenSSH SFTP subsystem"]
async fn assistant_sftp_binds_the_transport_revision_and_approval() {
    use crate::{hosts, AuthArgs, SshSession};
    let port = std::env::var("ANYTERM_SFTP_TEST_PORT")
        .unwrap()
        .parse()
        .unwrap();
    let root = std::env::var("ANYTERM_SFTP_TEST_DIRECTORY").unwrap();
    let local = tempfile::tempdir().unwrap();
    let route = Route {
        proxy: None,
        hops: vec![endpoint("127.0.0.1", port, "fixture".into(), "password")],
    };
    let chain = Arc::new(
        SshChain::connect(
            &route,
            Arc::new(KnownHosts::new(local.path().join("known_hosts"))),
            &FixtureAuth,
            None,
        )
        .await
        .unwrap(),
    );
    let auth = AuthArgs {
        host: "127.0.0.1".into(),
        port,
        username: "fixture".into(),
    };
    let identity = hosts::test_identity(port, &auth);
    let changed = hosts::test_identity(port.wrapping_add(1), &auth);
    let sessions = SshSessions::default();
    let shell = chain.session().channel_open_session().await.unwrap();
    let (_read, write) = shell.split();
    sessions.0.lock().await.insert(
        "tab".into(),
        SshSession {
            connection_id: "host".into(),
            host_identity: hosts::test_identity(port, &auth),
            proxy_enabled: false,
            output: Default::default(),
            recorder: Default::default(),
            handle: chain.session(),
            write: Arc::new(write),
            files: Some(Arc::new(Transport(chain))),
            transferring: Default::default(),
        },
    );
    let path = format!("{root}/{}.txt", uuid::Uuid::new_v4());
    assert!(sessions.output("host", &changed, "tab").await.is_err());
    assert!(list_for_session(&sessions, "host", &changed, "tab", None)
        .await
        .is_err());
    let runtime = Runtime::default();
    let write = FileWrite {
        path: path.clone(),
        content: "original".into(),
        revision: None,
    };
    assert!(write_text_for_session(
        &runtime,
        &sessions,
        "host",
        &identity,
        "tab",
        write.clone(),
        &|| { false }
    )
    .await
    .is_err());
    let doc = write_text_for_session(
        &runtime,
        &sessions,
        "host",
        &identity,
        "tab",
        write.clone(),
        &|| true,
    )
    .await
    .unwrap();
    assert_eq!(doc.text, "original");
    assert!(
        read_text_for_session(&sessions, "host", &changed, "tab", &path)
            .await
            .is_err()
    );
    assert!(write_text_for_session(
        &runtime,
        &sessions,
        "host",
        &identity,
        "tab",
        write.clone(),
        &|| true
    )
    .await
    .is_err());
    let replace = FileWrite {
        content: String::new(),
        revision: Some(doc.revision),
        ..write
    };
    let checks = AtomicU64::new(0);
    assert!(write_text_for_session(
        &runtime,
        &sessions,
        "host",
        &identity,
        "tab",
        replace.clone(),
        &|| checks.fetch_add(1, Ordering::SeqCst) == 0
    )
    .await
    .is_err());
    assert_eq!(checks.load(Ordering::SeqCst), 2);
    assert_eq!(
        read_text_for_session(&sessions, "host", &identity, "tab", &path)
            .await
            .unwrap()
            .text,
        "original"
    );
    let empty = write_text_for_session(
        &runtime,
        &sessions,
        "host",
        &identity,
        "tab",
        replace.clone(),
        &|| true,
    )
    .await
    .unwrap();
    assert!(empty.text.is_empty());
    assert!(write_text_for_session(
        &runtime,
        &sessions,
        "host",
        &identity,
        "tab",
        replace,
        &|| true
    )
    .await
    .is_err());
    let host = live_host_verified(&sessions, "host", &identity, "tab")
        .await
        .unwrap();
    connect(&host)
        .await
        .unwrap()
        .remove_file(path.as_str())
        .await
        .unwrap();
}
