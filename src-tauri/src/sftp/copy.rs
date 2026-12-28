use super::{checked_path, connect, detail, missing, regular, subsystem, Document, Host};
use russh_sftp::{
    client::{RawSftpSession, SftpSession},
    extensions,
    protocol::{FileAttributes, OpenFlags, SftpHandle},
};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use tokio::{
    fs,
    io::{AsyncRead, AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
};
use uuid::Uuid;

const BLOCK: usize = 32 * 1024;
const EDIT_LIMIT: u64 = 1024 * 1024;
const SOURCE_CHANGED: &str = "SFTP_SOURCE_CHANGED";
pub(super) const DESTINATION_CHANGED: &str = "SFTP_DESTINATION_CHANGED";
const METADATA_UNSUPPORTED: &str = "SFTP_METADATA_UNSUPPORTED";
const RESULT_UNCERTAIN: &str = "SFTP_RESULT_UNCERTAIN";
const PAUSED: &str = "SFTP_PAUSED";

pub(super) fn local_stage(path: &Path, id: Uuid) -> Result<PathBuf, String> {
    Ok(path
        .parent()
        .ok_or("SFTP_INVALID_PATH")?
        .join(format!(".anyterm-part-{id}")))
}

pub(super) fn remote_stage(path: &str, id: Uuid) -> Result<String, String> {
    checked_path(path)?;
    let (parent, name) = path.rsplit_once('/').ok_or("SFTP_INVALID_PATH")?;
    if name.is_empty() || name.starts_with(".anyterm-part-") {
        return Err("SFTP_INVALID_PATH".into());
    }
    Ok(format!("{parent}/.anyterm-part-{id}"))
}

// Compares all bytes before the resume point. Both readers end at that point on success.
async fn verify_prefix(
    source: &mut (impl AsyncRead + Unpin),
    partial: &mut (impl AsyncRead + Unpin),
    size: u64,
    cancelled: impl Fn() -> bool,
) -> Result<bool, String> {
    let mut source_buf = vec![0; BLOCK];
    let mut partial_buf = vec![0; BLOCK];
    let mut remaining = size;
    while remaining > 0 {
        if cancelled() {
            return Err(PAUSED.into());
        }
        let count = remaining.min(BLOCK as u64) as usize;
        source
            .read_exact(&mut source_buf[..count])
            .await
            .map_err(detail)?;
        partial
            .read_exact(&mut partial_buf[..count])
            .await
            .map_err(detail)?;
        if source_buf[..count] != partial_buf[..count] {
            return Ok(false);
        }
        remaining -= count as u64;
    }
    Ok(true)
}

async fn local_regular(path: &Path) -> Result<std::fs::Metadata, String> {
    let attrs = fs::symlink_metadata(path).await.map_err(detail)?;
    if !attrs.is_file() {
        return Err("SFTP_REGULAR_FILE_REQUIRED".into());
    }
    Ok(attrs)
}

pub(super) async fn download(
    host: &Host,
    remote: &str,
    local: &Path,
    id: Uuid,
    cancelled: impl Fn() -> bool + Copy,
    progress: impl Fn(u64, u64),
) -> Result<(), String> {
    let sftp = connect(host).await?;
    regular(&sftp, remote).await?;
    let mut source = sftp.open(remote).await.map_err(detail)?;
    let original = source.metadata().await.map_err(detail)?;
    let total = original.size.ok_or("SFTP_FILE_SIZE_UNAVAILABLE")?;
    let stage = local_stage(local, id)?;
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut target = match options.open(&stage).await {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            local_regular(&stage).await?;
            fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(&stage)
                .await
                .map_err(detail)?
        }
        Err(error) => return Err(detail(error)),
    };
    let attrs = target.metadata().await.map_err(detail)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if attrs.nlink() != 1 {
            return Err("SFTP_INVALID_PARTIAL".into());
        }
    }
    let mut bytes = attrs.len();
    if bytes > total || !verify_prefix(&mut source, &mut target, bytes, cancelled).await? {
        target.set_len(0).await.map_err(detail)?;
        target.rewind().await.map_err(detail)?;
        source.rewind().await.map_err(detail)?;
        bytes = 0;
    }
    progress(bytes, total);
    let mut buf = vec![0; 8 * BLOCK];
    while bytes < total {
        if cancelled() {
            return Err(PAUSED.into());
        }
        let count = (total - bytes).min(buf.len() as u64) as usize;
        source.read_exact(&mut buf[..count]).await.map_err(detail)?;
        target.write_all(&buf[..count]).await.map_err(detail)?;
        bytes += count as u64;
        progress(bytes, total);
    }
    let after = source.metadata().await.map_err(detail)?;
    if (after.size, after.mtime) != (original.size, original.mtime) {
        return Err(SOURCE_CHANGED.into());
    }
    target.sync_all().await.map_err(detail)?;
    if cancelled() {
        return Err(PAUSED.into());
    }
    drop(target);
    // Both paths are in the same directory. A failed rename leaves the destination untouched.
    fs::rename(stage, local).await.map_err(detail)
}

#[derive(Debug, PartialEq, Eq)]
enum CommitMode {
    Create,
    Replace,
}

fn commit_mode(
    expected: Option<&FileAttributes>,
    current: Option<&FileAttributes>,
) -> Result<CommitMode, String> {
    match (expected, current) {
        (None, None) => Ok(CommitMode::Create),
        (Some(old), Some(now))
            if now.is_regular()
                && (old.size, old.mtime, old.permissions)
                    == (now.size, now.mtime, now.permissions) =>
        {
            Ok(CommitMode::Replace)
        }
        _ => Err(DESTINATION_CHANGED.into()),
    }
}

struct RemoteWriter {
    raw: RawSftpSession,
    posix_rename: bool,
}

impl RemoteWriter {
    async fn connect(host: &Host) -> Result<Self, String> {
        let raw = RawSftpSession::new(subsystem(&host.transport).await?);
        let version = raw.init().await.map_err(detail)?;
        let supports = |name| {
            version
                .extensions
                .get(name)
                .is_some_and(|value| value == "1")
        };
        if !supports(extensions::FSYNC) {
            return Err("SFTP_SYNC_UNSUPPORTED".into());
        }
        Ok(Self {
            raw,
            posix_rename: supports(extensions::POSIX_RENAME),
        })
    }

    async fn stage(&self, path: &str, resume: bool) -> Result<SftpHandle, String> {
        let flags = OpenFlags::WRITE | OpenFlags::READ;
        let handle = if resume {
            self.raw.open(path, flags, FileAttributes::empty()).await
        } else {
            self.raw
                .open(
                    path,
                    flags | OpenFlags::CREATE | OpenFlags::EXCLUDE,
                    FileAttributes {
                        permissions: Some(0o600),
                        ..Default::default()
                    },
                )
                .await
        }
        .map_err(detail)?;
        Ok(handle.handle)
    }

    async fn commit(
        &self,
        stage: &str,
        destination: &str,
        expected: Option<&FileAttributes>,
    ) -> Result<(), String> {
        let current = match self.raw.lstat(destination).await {
            Ok(attrs) => Some(attrs.attrs),
            Err(error) if missing(&error) => None,
            Err(error) => return Err(detail(error)),
        };
        let result = match commit_mode(expected, current.as_ref())? {
            // SFTP v3 RENAME must fail if another writer creates the file after lstat.
            // Never upgrade a create to a replacing POSIX rename.
            CommitMode::Create => {
                let rename = self.raw.rename(stage, destination).await;
                if matches!(rename, Err(russh_sftp::client::error::Error::Status(_)))
                    && self.raw.lstat(destination).await.is_ok()
                {
                    return Err(DESTINATION_CHANGED.into());
                }
                rename.map(|_| ())
            }
            CommitMode::Replace if !self.posix_rename => {
                return Err("SFTP_ATOMIC_UNSUPPORTED".into())
            }
            CommitMode::Replace => self.raw.posix_rename(stage, destination).await.map(|_| ()),
        };
        result.map_err(|error| match error {
            russh_sftp::client::error::Error::Status(_) => detail(error),
            // A dropped channel or lost acknowledgement mid-rename leaves the remote commit uncertain.
            _ => RESULT_UNCERTAIN.into(),
        })
    }
}

// Persist the original overwrite precondition across pause, reconnect and restart.
// Older jobs without a snapshot are create-only.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub(super) struct Destination {
    size: Option<u64>,
    mtime: Option<u32>,
    permissions: u32,
}
pub(super) async fn upload_destination(
    sftp: &SftpSession,
    remote: &str,
) -> Result<Option<Destination>, String> {
    match sftp.symlink_metadata(remote).await {
        Ok(attrs) if attrs.is_regular() => Ok(Some(Destination {
            size: attrs.size,
            mtime: attrs.mtime,
            permissions: attrs.permissions.ok_or(METADATA_UNSUPPORTED)?,
        })),
        Ok(_) => Err("SFTP_REGULAR_FILE_REQUIRED".into()),
        Err(error) if missing(&error) => Ok(None),
        Err(error) => Err(detail(error)),
    }
}

#[cfg(desktop)]
pub(super) async fn upload(
    host: &Host,
    local: &Path,
    remote: &str,
    id: Uuid,
    expected: Option<Destination>,
    cancelled: impl Fn() -> bool + Copy,
    progress: impl Fn(u64, u64),
) -> Result<(), String> {
    local_regular(local).await?;
    let source = fs::File::open(local).await.map_err(detail)?;
    upload_file(host, source, remote, id, expected, cancelled, progress).await
}

pub(super) async fn upload_file(
    host: &Host,
    mut source: fs::File,
    remote: &str,
    id: Uuid,
    expected: Option<Destination>,
    cancelled: impl Fn() -> bool + Copy,
    progress: impl Fn(u64, u64),
) -> Result<(), String> {
    let original = source.metadata().await.map_err(detail)?;
    if !original.is_file() {
        return Err("SFTP_INVALID_PATH".into());
    }
    let total = original.len();
    let stage = remote_stage(remote, id)?;
    let sftp = connect(host).await?;
    if upload_destination(&sftp, remote).await? != expected {
        return Err(DESTINATION_CHANGED.into());
    }
    let existing_dest = expected.map(|snapshot| FileAttributes {
        size: snapshot.size,
        mtime: snapshot.mtime,
        permissions: Some(snapshot.permissions),
        ..Default::default()
    });
    let writer = RemoteWriter::connect(host).await?;
    let (mut bytes, resume) = match sftp.symlink_metadata(stage.as_str()).await {
        Ok(attrs) if attrs.is_regular() => (attrs.size.ok_or("SFTP_FILE_SIZE_UNAVAILABLE")?, true),
        Ok(_) => return Err("SFTP_INVALID_PARTIAL".into()),
        Err(error) if missing(&error) => (0, false),
        Err(error) => return Err(detail(error)),
    };
    let handle = writer.stage(&stage, resume).await?;
    let result: Result<(), String> = async {
        if bytes > 0 {
            let mut partial = sftp.open(stage.as_str()).await.map_err(detail)?;
            if bytes > total || !verify_prefix(&mut source, &mut partial, bytes, cancelled).await? {
                writer
                    .raw
                    .fsetstat(
                        handle.clone(),
                        FileAttributes {
                            size: Some(0),
                            ..Default::default()
                        },
                    )
                    .await
                    .map_err(detail)?;
                source.rewind().await.map_err(detail)?;
                bytes = 0;
            }
        }
        progress(bytes, total);
        // Keep a bounded set of requests in flight so latency doesn't throttle large uploads.
        while bytes < total {
            if cancelled() {
                return Err(PAUSED.into());
            }
            let mut requests = Vec::with_capacity(16);
            for _ in 0..16 {
                if bytes == total {
                    break;
                }
                let count = (total - bytes).min(BLOCK as u64) as usize;
                let mut buf = vec![0; count];
                source.read_exact(&mut buf).await.map_err(detail)?;
                requests.push(
                    writer
                        .raw
                        .write_nowait(handle.as_ref(), bytes, &buf)
                        .map_err(detail)?,
                );
                bytes += count as u64;
            }
            for request in requests {
                request.await.map_err(detail)?;
            }
            progress(bytes, total);
        }
        let after = source.metadata().await.map_err(detail)?;
        if after.len() != total || after.modified().ok() != original.modified().ok() {
            return Err(SOURCE_CHANGED.into());
        }
        // Preserve existing remote executable/file permissions on overwrite, or fail before replacing.
        if let Some(attrs) = &existing_dest {
            let perms = attrs.permissions.ok_or(METADATA_UNSUPPORTED)? & 0o7777;
            writer
                .raw
                .fsetstat(
                    handle.clone(),
                    FileAttributes {
                        permissions: Some(perms),
                        ..Default::default()
                    },
                )
                .await
                .map_err(|error| match error {
                    super::SftpError::Status(status)
                        if status.status_code == super::StatusCode::OpUnsupported =>
                    {
                        METADATA_UNSUPPORTED.to_owned()
                    }
                    other => detail(other),
                })?;
        } else {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let local_mode = original.permissions().mode() & 0o777;
                if local_mode & 0o111 != 0 {
                    let _ = writer
                        .raw
                        .fsetstat(
                            handle.clone(),
                            FileAttributes {
                                permissions: Some(local_mode),
                                ..Default::default()
                            },
                        )
                        .await;
                }
            }
        }
        writer.raw.fsync(handle.clone()).await.map_err(detail)?;
        Ok(())
    }
    .await;
    let closed = writer.raw.close(handle.clone()).await.map_err(detail);
    result?;
    closed?;
    if cancelled() {
        return Err(PAUSED.into());
    }
    writer.commit(&stage, remote, existing_dest.as_ref()).await
}

fn revision(text: &str, attrs: &FileAttributes) -> String {
    format!(
        "{:x}-{:o}-{}",
        Sha256::digest(text.as_bytes()),
        attrs.permissions.unwrap_or(0),
        attrs.mtime.unwrap_or(0)
    )
}

async fn document(sftp: &SftpSession, path: &str) -> Result<(Document, FileAttributes), String> {
    regular(sftp, path).await?;
    let file = sftp.open(path).await.map_err(detail)?;
    let attrs = file.metadata().await.map_err(detail)?;
    let mut buf = Vec::new();
    file.take(EDIT_LIMIT + 1)
        .read_to_end(&mut buf)
        .await
        .map_err(detail)?;
    if buf.len() as u64 > EDIT_LIMIT {
        return Err("SFTP_EDITOR_TOO_LARGE".into());
    }
    let text = String::from_utf8(buf).map_err(|_| "SFTP_EDITOR_UTF8")?;
    if text.contains('\0') {
        return Err("SFTP_EDITOR_UTF8".into());
    }
    Ok((
        Document {
            revision: revision(&text, &attrs),
            text,
        },
        attrs,
    ))
}

pub(super) async fn read_document(host: &Host, path: &str) -> Result<Document, String> {
    document(&connect(host).await?, path)
        .await
        .map(|(document, _)| document)
}

pub(super) async fn save_document(
    host: &Host,
    path: &str,
    text: String,
    expected_revision: String,
) -> Result<Document, String> {
    save_document_checked(host, path, text, expected_revision, &|| true).await
}

pub(super) async fn save_document_checked(
    host: &Host,
    path: &str,
    text: String,
    expected_revision: String,
    allowed: &(impl Fn() -> bool + Sync),
) -> Result<Document, String> {
    if text.len() as u64 > EDIT_LIMIT {
        return Err("SFTP_EDITOR_TOO_LARGE".into());
    }
    if text.contains('\0') {
        return Err("SFTP_EDITOR_UTF8".into());
    }
    let sftp = connect(host).await?;
    let (current, attrs) = document(&sftp, path).await?;
    if current.revision != expected_revision {
        return Err(SOURCE_CHANGED.into());
    }
    let permissions = attrs.permissions.ok_or("SFTP_INVALID_PERMISSIONS")? & 0o7777;
    let writer = RemoteWriter::connect(host).await?;
    let stage = remote_stage(path, Uuid::new_v4())?;
    if !allowed() {
        return Err("SFTP_ACCESS_REVOKED".into());
    }
    let handle = writer.stage(&stage, false).await?;
    let written = async {
        for (i, chunk) in text.as_bytes().chunks(BLOCK).enumerate() {
            writer
                .raw
                .write(handle.clone(), (i * BLOCK) as u64, chunk.to_vec())
                .await
                .map_err(detail)?;
        }
        writer
            .raw
            .fsetstat(
                handle.clone(),
                FileAttributes {
                    permissions: Some(permissions),
                    ..Default::default()
                },
            )
            .await
            .map_err(detail)?;
        writer.raw.fsync(handle.clone()).await.map_err(detail)?;
        writer
            .raw
            .fstat(handle.clone())
            .await
            .map(|info| info.attrs)
            .map_err(detail)
    }
    .await;
    let closed = writer.raw.close(handle.clone()).await.map_err(detail);
    let result = async {
        let written = written?;
        closed?;
        if document(&sftp, path).await?.0.revision != expected_revision {
            return Err(SOURCE_CHANGED.into());
        }
        if !allowed() {
            return Err("SFTP_ACCESS_REVOKED".into());
        }
        writer.commit(&stage, path, Some(&attrs)).await?;
        Ok(Document {
            revision: revision(&text, &written),
            text,
        })
    }
    .await;
    if result.is_err() {
        let _ = sftp.remove_file(stage).await;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upload_cannot_switch_from_create_to_replace() {
        let mut file = FileAttributes {
            permissions: Some(0o100644),
            size: Some(4),
            mtime: Some(1),
            ..Default::default()
        };
        assert_eq!(commit_mode(None, None), Ok(CommitMode::Create));
        assert_eq!(
            commit_mode(None, Some(&file)),
            Err(DESTINATION_CHANGED.into())
        );
        assert_eq!(
            commit_mode(Some(&file), None),
            Err(DESTINATION_CHANGED.into())
        );
        assert_eq!(
            commit_mode(Some(&file), Some(&file)),
            Ok(CommitMode::Replace)
        );
        let original = file.clone();
        file.permissions = Some(0o100600);
        assert_eq!(
            commit_mode(Some(&original), Some(&file)),
            Err(DESTINATION_CHANGED.into())
        );
        file.permissions = original.permissions;
        file.size = Some(5);
        assert_eq!(
            commit_mode(Some(&original), Some(&file)),
            Err(DESTINATION_CHANGED.into())
        );
    }
}
