//! Recovery Key files stay in the native process. The webview only receives vault status.
use super::*;
use crate::host_transfer::file_dialog;
#[cfg(mobile)]
use crate::mobile_files::FilePath;
use std::io::Read;
#[cfg(desktop)]
use std::io::Write;
#[cfg(desktop)]
use tauri_plugin_dialog::FilePath;

const FILE_ERROR: &str = "VAULT_FILE_ERROR";
const RECOVERY_FILE_LIMIT: usize = 256;

fn read_recovery(app: &AppHandle, path: FilePath) -> Result<Zeroizing<Vec<u8>>> {
    #[cfg(mobile)]
    let (file, _access) = crate::mobile_files::open(app, &path, false).map_err(|_| FILE_ERROR)?;
    #[cfg(desktop)]
    let file = {
        let _ = app;
        std::fs::File::open(path.into_path().map_err(|_| FILE_ERROR)?).map_err(|_| FILE_ERROR)?
    };
    let mut data = Zeroizing::new(Vec::new());
    file.take(RECOVERY_FILE_LIMIT as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| FILE_ERROR)?;
    if data.is_empty() || data.len() > RECOVERY_FILE_LIMIT {
        return Err(FILE_ERROR);
    }
    Ok(data)
}

fn write_recovery(app: &AppHandle, path: FilePath, bytes: &[u8]) -> Result<()> {
    #[cfg(mobile)]
    {
        crate::mobile_files::export(app, &path, bytes).map_err(|_| FILE_ERROR)
    }
    #[cfg(desktop)]
    {
        let _ = app;
        write_new_file(&path.into_path().map_err(|_| FILE_ERROR)?, bytes)
    }
}

#[cfg(desktop)]
fn write_new_file(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or(FILE_ERROR)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|_| FILE_ERROR)?;
    temp.write_all(bytes).map_err(|_| FILE_ERROR)?;
    temp.as_file().sync_all().map_err(|_| FILE_ERROR)?;
    // Never replace the user's only working key or an existing vault file.
    temp.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            "VAULT_FILE_EXISTS"
        } else {
            FILE_ERROR
        }
    })?;
    #[cfg(unix)]
    // The recovery file is already persisted even if syncing the parent directory is unsupported.
    let _ = std::fs::File::open(dir).and_then(|f| f.sync_all());
    Ok(())
}

#[tauri::command]
pub(crate) async fn vault_save_recovery(
    app: AppHandle,
) -> std::result::Result<Option<Status>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<Status>> {
        let name = format!("AnyTerm-Recovery-{}.txt", Uuid::new_v4().simple());
        let Some(path) = file_dialog(&app)
            .add_filter("AnyTerm Recovery Key", &["txt"])
            .set_file_name(name)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        // Acquire the lock after the picker so a screen lock during selection takes effect.
        let (_, status) = with_status(&app, |storage| {
            storage
                .broker
                .save_recovery(|bytes| write_recovery(&app, path, bytes))
        })?;
        Ok(Some(status))
    })
    .await
    .map_err(|_| FILE_ERROR)?
    .map_err(str::to_owned)
}

fn pick_recovery(app: &AppHandle) -> Result<Option<Zeroizing<Vec<u8>>>> {
    file_dialog(app)
        .add_filter("AnyTerm Recovery Key", &["txt"])
        .blocking_pick_file()
        .map(|path| read_recovery(app, path))
        .transpose()
}

#[tauri::command]
pub(crate) async fn vault_verify_recovery(
    app: AppHandle,
) -> std::result::Result<Option<Status>, String> {
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<Status>> {
        let Some(file) = pick_recovery(&app)? else {
            return Ok(None);
        };
        let (_, status) = with_status(&app, |storage| storage.broker.verify_recovery(&file))?;
        Ok(Some(status))
    })
    .await
    .map_err(|_| FILE_ERROR)?
    .map_err(str::to_owned)
}

#[tauri::command]
pub(crate) async fn vault_recover(
    app: AppHandle,
    passphrase: Zeroizing<String>,
) -> std::result::Result<Option<Status>, String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    tauri::async_runtime::spawn_blocking(move || -> Result<Option<Status>> {
        let Some(file) = pick_recovery(&app)? else {
            return Ok(None);
        };
        let (_, status) = with_status(&app, |storage| {
            storage.broker.recover(&file, &passphrase)?;
            storage.on_unlocked(&legacy);
            Ok(())
        })?;
        Ok(Some(status))
    })
    .await
    .map_err(|_| FILE_ERROR)?
    .map_err(str::to_owned)
}

#[cfg(all(test, desktop))]
mod tests {
    use super::*;

    #[test]
    fn recovery_file_is_private_and_never_overwrites_an_existing_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("key.txt");
        write_new_file(&path, b"example").unwrap();
        assert_eq!(write_new_file(&path, b"other"), Err("VAULT_FILE_EXISTS"));
        assert_eq!(std::fs::read(&path).unwrap(), b"example");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(path).unwrap().permissions().mode() & 0o077,
                0
            );
        }
    }
}
