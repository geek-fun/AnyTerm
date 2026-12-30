#[cfg(desktop)]
use std::path::{Path, PathBuf};
use std::{
    fs::File,
    io::{BufWriter, Write},
    sync::Mutex,
};
use tauri::{async_runtime::JoinHandle, AppHandle, Emitter, Manager};
use tokio::sync::{mpsc, Mutex as AsyncMutex};

const ERROR: &str = "TERMINAL_RECORDING_FAILED";
const SESSION_CLOSED: &str = "SSH_SESSION_NOT_FOUND";
const PENDING_CHUNKS: usize = 64;
type Log = strip_ansi_escapes::Writer<BufWriter<File>>;

#[derive(Default)]
pub(crate) struct Recorder {
    lifecycle: AsyncMutex<()>,
    state: Mutex<RecorderState>,
}

#[derive(Default)]
struct RecorderState {
    closed: bool,
    recording: Option<Recording>,
}

struct Recording {
    sender: Option<mpsc::Sender<Vec<u8>>>,
    writer: JoinHandle<Result<(), &'static str>>,
}

#[cfg(desktop)]
fn open_recording(path: &Path) -> Result<File, &'static str> {
    if path
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.is_symlink())
    {
        return Err(ERROR);
    }
    // The save dialog authorizes replacement. Replace the directory entry without
    // following links or truncating an existing file through its open handle.
    let dir = path.parent().ok_or(ERROR)?;
    tempfile::NamedTempFile::new_in(dir)
        .and_then(|file| file.persist(path).map_err(|failure| failure.error))
        .map_err(|_| ERROR)
}

impl Recorder {
    async fn start(
        &self,
        #[cfg(desktop)] path: PathBuf,
        #[cfg(mobile)] path: (AppHandle, crate::mobile_files::FilePath),
        report_error: impl FnOnce() + Send + 'static,
    ) -> Result<(), &'static str> {
        let _lifecycle = self.lifecycle.lock().await;
        {
            let state = self.state.lock().map_err(|_| ERROR)?;
            if state.closed {
                return Err(SESSION_CLOSED);
            }
            if state
                .recording
                .as_ref()
                .is_some_and(|recording| !recording.writer.inner().is_finished())
            {
                return Err(ERROR);
            }
        }

        #[cfg(mobile)]
        let (file, access) = tauri::async_runtime::spawn_blocking(move || {
            crate::mobile_files::open(&path.0, &path.1, true)
        })
        .await
        .map_err(|_| ERROR)?
        .map_err(|_| ERROR)?;
        #[cfg(desktop)]
        let file = tauri::async_runtime::spawn_blocking(move || open_recording(&path))
            .await
            .map_err(|_| ERROR)??;
        let (sender, mut receiver) = mpsc::channel::<Vec<u8>>(PENDING_CHUNKS);
        let writer = tauri::async_runtime::spawn_blocking(move || {
            #[cfg(mobile)]
            let _access = access;
            let mut writer = Log::new(BufWriter::new(file));
            while let Some(data) = receiver.blocking_recv() {
                if writer
                    .write_all(&data)
                    .and_then(|_| writer.flush())
                    .is_err()
                {
                    drop(receiver);
                    report_error();
                    return Err(ERROR);
                }
            }
            writer.flush().map_err(|_| ERROR)?;
            writer
                .into_inner()
                .map_err(|_| ERROR)?
                .get_ref()
                .sync_all()
                .map_err(|_| ERROR)
        });
        self.state.lock().map_err(|_| ERROR)?.recording = Some(Recording {
            sender: Some(sender),
            writer,
        });
        Ok(())
    }

    async fn stop(&self, closed: bool) -> Result<(), &'static str> {
        let _lifecycle = self.lifecycle.lock().await;
        let recording = {
            let mut state = self.state.lock().map_err(|_| ERROR)?;
            state.closed |= closed;
            state.recording.take()
        };
        if let Some(Recording { sender, writer }) = recording {
            drop(sender);
            writer.await.map_err(|_| ERROR)??;
        }
        Ok(())
    }

    fn enqueue(&self, data: &[u8]) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| ERROR)?;
        let Some(recording) = &mut state.recording else {
            return Ok(());
        };
        let Some(sender) = &recording.sender else {
            return Ok(());
        };
        match sender.try_reserve() {
            Ok(slot) => {
                slot.send(data.to_vec());
                return Ok(());
            }
            Err(mpsc::error::TrySendError::Closed(_)) => return Ok(()),
            Err(mpsc::error::TrySendError::Full(_)) => {}
        }
        // A slow disk must not delay the PTY or silently omit parts of a log.
        recording.sender = None;
        Err(ERROR)
    }

    pub(crate) fn output(&self, app: &AppHandle, session_id: &str, data: &[u8]) {
        if self.enqueue(data).is_err() {
            let _ = app.emit("terminal-recording-error", session_id);
        }
    }

    pub(crate) async fn close(&self, app: &AppHandle, session_id: &str) {
        if self.stop(true).await.is_err() {
            let _ = app.emit("terminal-recording-error", session_id);
        }
    }
}

async fn recorder(app: &AppHandle, id: &str) -> Option<std::sync::Arc<Recorder>> {
    let recorder = app.state::<crate::SshSessions>().recorder(id).await;
    #[cfg(any(desktop, target_env = "ohos"))]
    let recorder = recorder.or_else(|| app.state::<crate::local_terminal::Sessions>().recorder(id));
    recorder
}

#[tauri::command]
pub(crate) async fn start_terminal_recording(
    app: AppHandle,
    session_id: String,
) -> Result<Option<String>, &'static str> {
    let recorder = recorder(&app, &session_id).await.ok_or(SESSION_CLOSED)?;
    let dialog_app = app.clone();
    let path = tauri::async_runtime::spawn_blocking(move || {
        let name = format!(
            "anyterm-{}.log",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        );
        crate::host_transfer::file_dialog(&dialog_app)
            .add_filter("Text log", &["log", "txt"])
            .set_file_name(name)
            .blocking_save_file()
    })
    .await
    .map_err(|_| ERROR)?;
    let Some(path) = path else {
        return Ok(None);
    };
    #[cfg(desktop)]
    let (path, display_path) = {
        let path = path.into_path().map_err(|_| ERROR)?;
        let display_path = path.to_string_lossy().into_owned();
        (path, display_path)
    };
    #[cfg(mobile)]
    let (path, display_path) = {
        let name = crate::mobile_files::name(&app, &path)
            .await
            .unwrap_or_else(|_| "anyterm.log".to_owned());
        ((app.clone(), path), name)
    };
    recorder
        .start(path, move || {
            let _ = app.emit("terminal-recording-error", &session_id);
        })
        .await?;
    Ok(Some(display_path))
}

#[tauri::command]
pub(crate) async fn stop_terminal_recording(
    app: AppHandle,
    session_id: String,
) -> Result<(), &'static str> {
    let Some(recorder) = recorder(&app, &session_id).await else {
        return Ok(());
    };
    recorder.stop(false).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn replaces_an_existing_log_and_drains_queued_utf8_on_close() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("session.log");
        std::fs::write(&path, b"the previous recording").unwrap();
        let recorder = Recorder::default();
        recorder.start(path.clone(), || {}).await.unwrap();
        assert!(recorder.start(path.clone(), || {}).await.is_err());
        recorder.enqueue(b"\x1b[3").unwrap();
        recorder.enqueue(b"1mhello \xe4").unwrap();
        recorder.enqueue(b"\xbd\xa0\x1b[0m\r\n").unwrap();
        recorder.stop(true).await.unwrap();
        recorder.enqueue(b"after close").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "hello 你\n");
        assert_eq!(
            recorder.start(temp.path().join("another.log"), || {}).await,
            Err(SESSION_CLOSED)
        );
    }

    #[tokio::test]
    async fn a_full_queue_stops_recording_without_waiting_on_the_writer() {
        let (sender, _receiver) = mpsc::channel(1);
        let recorder = Recorder::default();
        recorder.state.lock().unwrap().recording = Some(Recording {
            sender: Some(sender),
            writer: tauri::async_runtime::spawn(std::future::pending()),
        });
        recorder.enqueue(b"first").unwrap();
        assert_eq!(recorder.enqueue(b"overflow"), Err(ERROR));
        recorder.enqueue(b"later").unwrap();
        recorder
            .state
            .lock()
            .unwrap()
            .recording
            .take()
            .unwrap()
            .writer
            .abort();
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_destination_leaves_the_target_intact() {
        let temp = tempfile::tempdir().unwrap();
        let target = temp.path().join("target");
        let link = temp.path().join("link");
        std::fs::write(&target, b"original").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(open_recording(&link).is_err());
        assert_eq!(std::fs::read(target).unwrap(), b"original");
    }
}
