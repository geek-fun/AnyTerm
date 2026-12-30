//! Native file handles for transfers over a terminal channel.
use crate::{host_transfer::file_dialog, SshSessions};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Serialize;
#[cfg(desktop)]
use std::path::{Path, PathBuf};
use std::{collections::HashMap, sync::Arc};
#[cfg(desktop)]
type Output = PathBuf;
#[cfg(mobile)]
type Output = crate::mobile_files::FilePath;
use tauri::{ipc::Response, AppHandle, State};
use tempfile::TempPath;
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt, SeekFrom},
    sync::Mutex,
};

const MAX_CHUNK: usize = 1024 * 1024;
const CLOSED: &str = "TERMINAL_TRANSFER_CLOSED";
const INVALID_NAME: &str = "TERMINAL_TRANSFER_NAME";

type Handles = HashMap<String, Arc<Mutex<FileHandle>>>;

enum FileHandle {
    Read {
        file: File,
        #[cfg(mobile)]
        _access: crate::mobile_files::Access,
    },
    Write {
        file: File,
        stage: TempPath,
        destination: Output,
    },
    #[cfg(desktop)]
    Directory(PathBuf),
    #[cfg(mobile)]
    AskPerFile,
}

#[derive(Default)]
pub(crate) struct Runtime(Mutex<HashMap<String, Handles>>);

impl Runtime {
    pub(crate) async fn clear(&self, session_id: &str) {
        self.0.lock().await.remove(session_id);
    }

    async fn add(
        &self,
        sessions: &SshSessions,
        session: &str,
        handle: FileHandle,
    ) -> Result<String, String> {
        let mut handles = self.0.lock().await;
        if !sessions.0.lock().await.contains_key(session) {
            return Err(CLOSED.into());
        }
        let id = uuid::Uuid::new_v4().to_string();
        handles
            .entry(session.into())
            .or_default()
            .insert(id.clone(), Arc::new(Mutex::new(handle)));
        Ok(id)
    }

    async fn get(&self, session: &str, handle: &str) -> Result<Arc<Mutex<FileHandle>>, String> {
        self.0
            .lock()
            .await
            .get(session)
            .and_then(|handles| handles.get(handle))
            .cloned()
            .ok_or_else(|| CLOSED.into())
    }
}

fn detail(error: impl std::fmt::Display) -> String {
    format!("TERMINAL_TRANSFER_IO: {error}")
}

pub(crate) fn safe_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    !name.is_empty()
        && name.len() <= 240
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '*', '?', '<', '>', '|', '"'])
        && !name.chars().any(char::is_control)
        && !matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

#[derive(Serialize)]
pub(crate) struct Source {
    id: String,
    name: String,
    size: u64,
}

#[tauri::command]
pub(crate) async fn terminal_pick_sources(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    sessions: State<'_, SshSessions>,
    session_id: String,
    multiple: bool,
) -> Result<Vec<Source>, String> {
    #[cfg(mobile)]
    let reader = app.clone();
    let paths = tauri::async_runtime::spawn_blocking(move || {
        let dialog = file_dialog(&app);
        if multiple {
            dialog.blocking_pick_files().unwrap_or_default()
        } else {
            dialog.blocking_pick_file().into_iter().collect()
        }
    })
    .await
    .map_err(detail)?;
    let mut files = Vec::with_capacity(paths.len());
    for path in paths {
        #[cfg(mobile)]
        let (name, file, access) = {
            let name = crate::mobile_files::name(&reader, &path).await?;
            let app = reader.clone();
            let (file, access) = tauri::async_runtime::spawn_blocking(move || {
                crate::mobile_files::open(&app, &path, false)
            })
            .await
            .map_err(detail)?
            .map_err(|_| INVALID_NAME)?;
            (name, File::from_std(file), access)
        };
        #[cfg(desktop)]
        let (name, file) = {
            let path = path.into_path().map_err(detail)?;
            let name = path
                .file_name()
                .and_then(|part| part.to_str())
                .filter(|name| safe_name(name))
                .ok_or(INVALID_NAME)?
                .to_owned();
            let file = File::open(&path).await.map_err(detail)?;
            (name, file)
        };
        let attrs = file.metadata().await.map_err(detail)?;
        if !attrs.is_file() {
            return Err(INVALID_NAME.into());
        }
        let id = runtime
            .add(
                &sessions,
                &session_id,
                FileHandle::Read {
                    file,
                    #[cfg(mobile)]
                    _access: access,
                },
            )
            .await?;
        files.push(Source {
            id,
            name,
            size: attrs.len(),
        });
    }
    Ok(files)
}

#[tauri::command]
pub(crate) async fn terminal_pick_destination(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    sessions: State<'_, SshSessions>,
    session_id: String,
    directory: bool,
) -> Result<Option<String>, String> {
    #[cfg(mobile)]
    if directory {
        return runtime
            .add(&sessions, &session_id, FileHandle::AskPerFile)
            .await
            .map(Some);
    }
    let path = tauri::async_runtime::spawn_blocking(move || {
        let dialog = file_dialog(&app);
        #[cfg(desktop)]
        if directory {
            return dialog.blocking_pick_folder();
        }
        dialog.set_file_name("download").blocking_save_file()
    })
    .await
    .map_err(detail)?;
    let Some(path) = path else {
        return Ok(None);
    };
    #[cfg(mobile)]
    let handle = staged(path).await?;
    #[cfg(desktop)]
    let handle = {
        let path = path.into_path().map_err(detail)?;
        if directory {
            FileHandle::Directory(path)
        } else {
            staged(path).await?
        }
    };
    runtime.add(&sessions, &session_id, handle).await.map(Some)
}

async fn staged(destination: Output) -> Result<FileHandle, String> {
    #[cfg(mobile)]
    let parent = std::env::temp_dir();
    #[cfg(desktop)]
    let parent = destination.parent().ok_or(INVALID_NAME)?.to_owned();
    let (file, stage) = tokio::task::spawn_blocking(move || {
        tempfile::NamedTempFile::new_in(parent).map(tempfile::NamedTempFile::into_parts)
    })
    .await
    .map_err(detail)?
    .map_err(detail)?;
    Ok(FileHandle::Write {
        file: File::from_std(file),
        stage,
        destination,
    })
}

#[derive(Serialize)]
pub(crate) struct Destination {
    id: String,
    name: String,
}

#[tauri::command]
pub(crate) async fn terminal_receive_file(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    sessions: State<'_, SshSessions>,
    session_id: String,
    directory: String,
    name: String,
) -> Result<Destination, String> {
    if !safe_name(&name) {
        return Err(INVALID_NAME.into());
    }
    let handle = runtime.get(&session_id, &directory).await?;
    #[cfg(mobile)]
    let destination = {
        if !matches!(*handle.lock().await, FileHandle::AskPerFile) {
            return Err(INVALID_NAME.into());
        }
        let suggested = name.clone();
        tauri::async_runtime::spawn_blocking(move || {
            file_dialog(&app)
                .set_file_name(suggested)
                .blocking_save_file()
        })
        .await
        .map_err(detail)?
        .ok_or(CLOSED)?
    };
    #[cfg(desktop)]
    let (name, destination) = {
        let _ = app;
        let FileHandle::Directory(dir) = &*handle.lock().await else {
            return Err(INVALID_NAME.into());
        };
        let dir = dir.clone();
        unused_name(&dir, name).await?
    };
    let id = runtime
        .add(&sessions, &session_id, staged(destination).await?)
        .await?;
    Ok(Destination { id, name })
}

#[cfg(desktop)]
async fn unused_name(dir: &Path, name: String) -> Result<(String, PathBuf), String> {
    for index in 0..1000 {
        let candidate = if index == 0 {
            name.clone()
        } else {
            format!("{name}.{index}")
        };
        let path = dir.join(&candidate);
        match tokio::fs::symlink_metadata(&path).await {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok((candidate, path))
            }
            Err(error) => return Err(detail(error)),
        }
    }
    Err(INVALID_NAME.into())
}

#[tauri::command]
pub(crate) async fn terminal_read_file(
    runtime: State<'_, Runtime>,
    session_id: String,
    id: String,
    offset: u64,
    count: usize,
) -> Result<Response, String> {
    if count > MAX_CHUNK {
        return Err(INVALID_NAME.into());
    }
    let handle = runtime.get(&session_id, &id).await?;
    let FileHandle::Read { file, .. } = &mut *handle.lock().await else {
        return Err(CLOSED.into());
    };
    let mut data = vec![0; count];
    file.seek(SeekFrom::Start(offset)).await.map_err(detail)?;
    file.read_exact(&mut data).await.map_err(detail)?;
    Ok(Response::new(data))
}

#[tauri::command]
pub(crate) async fn terminal_write_file(
    runtime: State<'_, Runtime>,
    session_id: String,
    id: String,
    data: String,
) -> Result<(), String> {
    if data.len() > MAX_CHUNK.div_ceil(3) * 4 {
        return Err(INVALID_NAME.into());
    }
    let data = STANDARD.decode(data).map_err(detail)?;
    let handle = runtime.get(&session_id, &id).await?;
    let FileHandle::Write { file, .. } = &mut *handle.lock().await else {
        return Err(CLOSED.into());
    };
    file.write_all(&data).await.map_err(detail)
}

#[tauri::command]
pub(crate) async fn terminal_finish_file(
    app: AppHandle,
    runtime: State<'_, Runtime>,
    session_id: String,
    id: String,
    replace: bool,
) -> Result<(), String> {
    let handle = runtime
        .0
        .lock()
        .await
        .get_mut(&session_id)
        .and_then(|handles| handles.remove(&id))
        .ok_or(CLOSED)?;
    let FileHandle::Write {
        file,
        stage,
        destination,
    } = Arc::try_unwrap(handle).map_err(|_| CLOSED)?.into_inner()
    else {
        return Err(CLOSED.into());
    };
    file.sync_all().await.map_err(detail)?;
    drop(file);
    #[cfg(mobile)]
    {
        let _ = replace;
        return crate::mobile_files::export_stage(&app, destination, stage).await;
    }
    #[cfg(desktop)]
    {
        let _ = app;
        // Only XMODEM's explicit Save dialog grants replacement of a local destination.
        if replace {
            stage.persist(destination).map_err(detail)?;
        } else {
            stage.persist_noclobber(destination).map_err(detail)?;
        }
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn terminal_clear_files(
    runtime: State<'_, Runtime>,
    session_id: String,
) -> Result<(), String> {
    runtime.clear(&session_id).await;
    Ok(())
}
