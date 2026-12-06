use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

const ERROR: &str = "TERMINAL_RECORDING_FAILED";
const SESSION_CLOSED: &str = "SSH_SESSION_NOT_FOUND";
type Log = strip_ansi_escapes::Writer<File>;

#[derive(Default)]
pub(crate) struct Recorder {
    active_recording: AtomicU64,
    state: Mutex<RecorderState>,
}

#[derive(Default)]
struct RecorderState {
    closed: bool,
    generation: u64,
    writer: Option<Log>,
}

impl Recorder {
    fn start(&self, path: &Path) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| ERROR)?;
        if state.closed {
            return Err(SESSION_CLOSED);
        }
        if state.writer.is_some() {
            return Err(ERROR);
        }
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(path).map_err(|_| ERROR)?;
        state.generation += 1;
        state.writer = Some(Log::new(file));
        self.active_recording
            .store(state.generation, Ordering::Release);
        Ok(())
    }

    fn stop(&self, closed: bool) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| ERROR)?;
        state.closed |= closed;
        self.active_recording.store(0, Ordering::Release);
        if let Some(mut writer) = state.writer.take() {
            writer.flush().map_err(|_| ERROR)?;
            writer
                .into_inner()
                .map_err(|_| ERROR)?
                .sync_all()
                .map_err(|_| ERROR)?;
        }
        Ok(())
    }

    fn write(&self, generation: u64, data: &[u8]) -> Result<(), &'static str> {
        let mut state = self.state.lock().map_err(|_| ERROR)?;
        if state.generation != generation {
            return Ok(());
        }
        if let Some(writer) = &mut state.writer {
            if writer.write_all(data).and_then(|_| writer.flush()).is_err() {
                state.writer = None;
                self.active_recording.store(0, Ordering::Release);
                return Err(ERROR);
            }
        }
        Ok(())
    }

    pub(crate) async fn output(self: &Arc<Self>, app: &AppHandle, session_id: &str, data: &[u8]) {
        let generation = self.active_recording.load(Ordering::Acquire);
        if generation == 0 {
            return;
        }
        let recorder = self.clone();
        let data = data.to_vec();
        if !matches!(
            tauri::async_runtime::spawn_blocking(move || recorder.write(generation, &data)).await,
            Ok(Ok(()))
        ) {
            let _ = app.emit("terminal-recording-error", session_id);
        }
    }

    pub(crate) async fn close(self: Arc<Self>, app: &AppHandle, session_id: &str) {
        if !matches!(
            tauri::async_runtime::spawn_blocking(move || self.stop(true)).await,
            Ok(Ok(()))
        ) {
            let _ = app.emit("terminal-recording-error", session_id);
        }
    }
}

#[tauri::command]
pub(crate) async fn start_terminal_recording(
    app: AppHandle,
    sessions: State<'_, crate::SshSessions>,
    session_id: String,
) -> Result<Option<String>, &'static str> {
    let recorder = sessions.recorder(&session_id).await.ok_or(SESSION_CLOSED)?;
    tauri::async_runtime::spawn_blocking(move || {
        let name = format!(
            "anyterm-{}.log",
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        );
        let Some(path) = app
            .dialog()
            .file()
            .add_filter("Text log", &["log", "txt"])
            .set_file_name(name)
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let path = path.into_path().map_err(|_| ERROR)?;
        recorder.start(&path)?;
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|_| ERROR)?
}

#[tauri::command]
pub(crate) async fn stop_terminal_recording(
    sessions: State<'_, crate::SshSessions>,
    session_id: String,
) -> Result<(), &'static str> {
    let Some(recorder) = sessions.recorder(&session_id).await else {
        return Ok(());
    };
    tauri::async_runtime::spawn_blocking(move || recorder.stop(false))
        .await
        .map_err(|_| ERROR)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_plain_utf8_across_pty_chunks_and_stops_at_session_close() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("session.log");
        let recorder = Recorder::default();
        recorder.start(&path).unwrap();
        assert!(recorder.start(&path).is_err());
        let generation = recorder.active_recording.load(Ordering::Acquire);
        recorder.write(generation, b"\x1b[3").unwrap();
        recorder.write(generation, b"1mhello \xe4").unwrap();
        recorder.write(generation, b"\xbd\xa0\x1b[0m\r\n").unwrap();
        recorder.stop(true).unwrap();
        recorder.write(generation, b"after close").unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "hello 你\n");
        assert_eq!(
            recorder.start(&temp.path().join("another.log")),
            Err(SESSION_CLOSED)
        );
    }

    #[test]
    fn an_in_flight_write_cannot_contaminate_a_later_recording() {
        let temp = tempfile::tempdir().unwrap();
        let recorder = Recorder::default();
        recorder.start(&temp.path().join("first.log")).unwrap();
        let first = recorder.active_recording.load(Ordering::Acquire);
        recorder.stop(false).unwrap();
        let second = temp.path().join("second.log");
        recorder.start(&second).unwrap();
        recorder.write(first, b"old output").unwrap();
        recorder.stop(false).unwrap();
        assert_eq!(std::fs::read(second).unwrap(), b"");
    }
}
