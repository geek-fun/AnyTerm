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
    let mut shell = transport.0.session().channel_open_session().await.unwrap();
    shell
        .request_pty(true, "xterm", 80, 24, 0, 0, &[])
        .await
        .unwrap();
    assert!(matches!(
        shell.wait().await,
        Some(russh::ChannelMsg::Success)
    ));
    shell.request_shell(true).await.unwrap();
    assert!(matches!(
        shell.wait().await,
        Some(russh::ChannelMsg::Success)
    ));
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
    let transferred = AtomicU64::new(0);
    let cutoff = 3 * 1024 * 1024;
    let record = |bytes, total| {
        assert_eq!(total, data.len() as u64);
        transferred.store(bytes, Ordering::Relaxed);
    };
    let checked = || transferred.load(Ordering::Relaxed) >= cutoff;
    let upload = uuid::Uuid::new_v4();
    let result = copy::upload(&host, &source, &path, upload, checked, record).await;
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
    drop(transport);
    copy::upload(&host, &source, &path, upload, || false, resume)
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
