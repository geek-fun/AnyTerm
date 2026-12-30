//! A document picker grants access to a document, not its parent directory.
use std::{
    fs::File,
    io::{self, Write},
    path::Path,
};
use tauri::AppHandle;
#[cfg(not(target_env = "ohos"))]
pub(crate) use tauri_plugin_fs::FilePath;
#[cfg(not(target_env = "ohos"))]
use tauri_plugin_fs::{FsExt, OpenOptions};
#[cfg(target_env = "ohos")]
pub(crate) type FilePath = std::path::PathBuf;

pub(crate) struct Access {
    #[cfg(target_os = "ios")]
    scope: Option<(AppHandle, FilePath)>,
}
#[cfg(target_os = "ios")]
impl Drop for Access {
    fn drop(&mut self) {
        if let Some((app, path)) = self.scope.take() {
            let _ = app.fs().stop_accessing_security_scoped_resource(path);
        }
    }
}

#[cfg(target_env = "ohos")]
pub(crate) fn open(_app: &AppHandle, path: &FilePath, write: bool) -> io::Result<(File, Access)> {
    let file = File::options()
        .read(!write)
        .write(write)
        .create(write)
        .truncate(write)
        .open(path)?;
    Ok((file, Access {}))
}

#[cfg(not(target_env = "ohos"))]
pub(crate) fn open(app: &AppHandle, path: &FilePath, write: bool) -> io::Result<(File, Access)> {
    let mut options = OpenOptions::new();
    options.read(!write).write(write).truncate(write);
    let file = app.fs().open(path.clone(), options)?;
    let access = Access {
        #[cfg(target_os = "ios")]
        scope: matches!(path, FilePath::Url(_)).then(|| (app.clone(), path.clone())),
    };
    Ok((file, access))
}

pub(crate) async fn name(app: &AppHandle, path: &FilePath) -> Result<String, String> {
    #[cfg(target_os = "android")]
    if let FilePath::Url(uri) = path {
        let response = tauri_plugin_mobile_account::native(
            app,
            "documentName",
            serde_json::json!({"value":uri.as_str()}),
        )
        .await?;
        return response["value"]
            .as_str()
            .filter(|s| crate::terminal_files::safe_name(s))
            .map(str::to_owned)
            .ok_or_else(|| "SFTP_INVALID_PATH".to_string());
    }
    #[cfg(not(target_os = "android"))]
    let _ = app;
    #[cfg(not(target_env = "ohos"))]
    let path = path.clone().into_path().ok();
    #[cfg(target_env = "ohos")]
    let path = Some(path);
    path.and_then(|p| p.file_name()?.to_str().map(str::to_owned))
        .filter(|s| crate::terminal_files::safe_name(s))
        .ok_or_else(|| "SFTP_INVALID_PATH".to_string())
}

pub(crate) fn export(
    app: &AppHandle,
    path: &FilePath,
    mut source: impl io::Read,
) -> io::Result<()> {
    let (mut file, _access) = open(app, path, true)?;
    io::copy(&mut source, &mut file)?;
    file.flush()
}

pub(crate) async fn export_stage(
    app: &AppHandle,
    path: FilePath,
    stage: impl AsRef<Path> + Send + 'static,
) -> Result<(), String> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let file = File::open(stage.as_ref())?;
        export(&app, &path, file)
    })
    .await
    .map_err(|_| "SFTP_INVALID_PATH")?
    .map_err(|_| "SFTP_INVALID_PATH".to_owned())
}
