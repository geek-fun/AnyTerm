mod shells;

use base64::{engine::general_purpose::STANDARD, Engine};
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
#[cfg(unix)]
use std::io;
use std::{
    collections::HashMap,
    io::{Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};
use tauri::{async_runtime::spawn_blocking, ipc::Channel, AppHandle, State};

use crate::terminal_recording::Recorder;

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const NOT_FOUND: &str = "LOCAL_SESSION_NOT_FOUND";

struct Session {
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Box<dyn Write + Send>>,
    stop: mpsc::Sender<()>,
    recorder: Arc<Recorder>,
}

#[derive(Clone, Default)]
pub(crate) struct Sessions(Arc<Mutex<HashMap<String, Arc<Session>>>>);

impl Sessions {
    fn get(&self, id: &str) -> Option<Arc<Session>> {
        self.0.lock().unwrap().get(id).cloned()
    }

    pub(crate) fn recorder(&self, id: &str) -> Option<Arc<Recorder>> {
        self.get(id).map(|session| Arc::clone(&session.recorder))
    }

    pub(crate) fn shutdown(&self) {
        let sessions: Vec<_> = self.0.lock().unwrap().values().cloned().collect();
        for session in sessions {
            let _ = session.stop.send(());
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OpenArgs {
    session_id: String,
    shell_id: String,
    cols: u16,
    rows: u16,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        // ConPTY takes signed 16-bit coordinates.
        cols: cols.clamp(1, i16::MAX as u16),
        rows: rows.clamp(1, i16::MAX as u16),
        pixel_width: 0,
        pixel_height: 0,
    }
}

#[cfg(unix)]
fn pty_io(master: &dyn MasterPty) -> io::Result<(std::fs::File, Box<dyn Write + Send>)> {
    use std::os::fd::BorrowedFd;

    let fd = master
        .as_raw_fd()
        .ok_or_else(|| io::Error::other("PTY descriptor unavailable"))?;
    // The master owns the descriptor for the duration of these clones.
    let fd = unsafe { BorrowedFd::borrow_raw(fd) };
    Ok((
        fd.try_clone_to_owned()?.into(),
        Box::new(std::fs::File::from(fd.try_clone_to_owned()?)),
    ))
}

#[cfg(windows)]
fn pty_io(master: &dyn MasterPty) -> Result<(Box<dyn Read + Send>, Box<dyn Write + Send>), String> {
    let reader = master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = master.take_writer().map_err(|e| e.to_string())?;
    Ok((reader, writer))
}

#[cfg(unix)]
fn read_output(mut reader: std::fs::File, exited: &AtomicBool, mut output: impl FnMut(&[u8])) {
    use std::{os::fd::AsRawFd, time::Instant};

    let mut buffer = [0; 8192];
    let mut fd = libc::pollfd {
        fd: reader.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    let mut drain_until = None;
    loop {
        // A background process can keep the slave open after the shell has exited.
        let timeout = if exited.load(Ordering::Acquire) {
            let deadline = drain_until.get_or_insert_with(|| Instant::now() + POLL_INTERVAL);
            if Instant::now() >= *deadline {
                break;
            }
            0
        } else {
            POLL_INTERVAL.as_millis() as i32
        };
        match unsafe { libc::poll(&mut fd, 1, timeout) } {
            0 if timeout != 0 => continue,
            result
                if result < 0
                    && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted =>
            {
                continue
            }
            result if result <= 0 => break,
            _ => {}
        }
        match reader.read(&mut buffer) {
            Ok(count) if count > 0 => output(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            _ => break,
        }
    }
}

#[cfg(windows)]
fn read_output(mut reader: Box<dyn Read + Send>, _: &AtomicBool, mut output: impl FnMut(&[u8])) {
    let mut buffer = [0; 8192];
    while let Ok(count) = reader.read(&mut buffer) {
        if count == 0 {
            break;
        }
        output(&buffer[..count]);
    }
}

fn reap(child: &mut dyn Child, stop: mpsc::Receiver<()>) {
    loop {
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(_)) => return,
            Err(_) => break,
        }
        if !matches!(
            stop.recv_timeout(POLL_INTERVAL),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[tauri::command]
pub(crate) async fn list_local_shells() -> Result<Vec<shells::Shell>, String> {
    shells::list().await
}

#[tauri::command]
pub(crate) async fn local_open(
    app: AppHandle,
    sessions: State<'_, Sessions>,
    args: OpenArgs,
    on_event: Channel<Option<String>>,
) -> Result<(), String> {
    let command = shells::command(&args.shell_id).await?;
    let sessions = sessions.inner().clone();
    spawn_blocking(move || open(app, sessions, args, command, on_event))
        .await
        .map_err(|_| "LOCAL_TERMINAL_OPEN_FAILED")?
}

fn open(
    app: AppHandle,
    sessions: Sessions,
    args: OpenArgs,
    command: CommandBuilder,
    channel: Channel<Option<String>>,
) -> Result<(), String> {
    let id = args.session_id;
    let pair = native_pty_system()
        .openpty(size(args.cols, args.rows))
        .map_err(|e| format!("LOCAL_TERMINAL_OPEN_FAILED: {e}"))?;
    let (reader, writer) =
        pty_io(&*pair.master).map_err(|e| format!("LOCAL_TERMINAL_OPEN_FAILED: {e}"))?;
    let mut registry = sessions.0.lock().unwrap();
    if registry.contains_key(&id) {
        return Err("LOCAL_SESSION_ALREADY_CONNECTED".into());
    }
    let mut child = pair
        .slave
        .spawn_command(command)
        .map_err(|e| format!("LOCAL_TERMINAL_OPEN_FAILED: {e}"))?;
    drop(pair.slave);

    let (stop, stop_signal) = mpsc::channel();
    let session = Arc::new(Session {
        master: Mutex::new(Some(pair.master)),
        writer: Mutex::new(writer),
        stop,
        recorder: Arc::new(Recorder::default()),
    });
    registry.insert(id.clone(), Arc::clone(&session));
    drop(registry);

    let exited = Arc::new(AtomicBool::new(false));
    let read = spawn_blocking({
        let exited = Arc::clone(&exited);
        let app = app.clone();
        let id = id.clone();
        let channel = channel.clone();
        let recorder = Arc::clone(&session.recorder);
        let stop = session.stop.clone();
        move || {
            let mut channel_open = true;
            read_output(reader, &exited, |data| {
                recorder.output(&app, &id, data);
                if channel_open && channel.send(Some(STANDARD.encode(data))).is_err() {
                    channel_open = false;
                    let _ = stop.send(());
                }
            });
        }
    });
    tauri::async_runtime::spawn(async move {
        let recorder = Arc::clone(&session.recorder);
        let reaped_id = id.clone();
        let _ = spawn_blocking(move || {
            reap(&mut *child, stop_signal);
            exited.store(true, Ordering::Release);
            // ConPTY must be closed before the reader gets EOF.
            let master = session.master.lock().unwrap().take();
            drop(master);
            sessions.0.lock().unwrap().remove(&reaped_id);
        })
        .await;
        let _ = read.await;
        recorder.close(&app, &id).await;
        let _ = channel.send(None);
    });
    Ok(())
}

#[tauri::command]
pub(crate) async fn local_write(
    sessions: State<'_, Sessions>,
    session_id: String,
    data: String,
    binary: Option<bool>,
) -> Result<(), String> {
    let session = sessions.get(&session_id).ok_or(NOT_FOUND)?;
    let data = if binary.unwrap_or(false) {
        STANDARD
            .decode(data)
            .map_err(|_| "LOCAL_INVALID_BINARY_DATA")?
    } else {
        data.into_bytes()
    };
    spawn_blocking(move || {
        session
            .writer
            .lock()
            .unwrap()
            .write_all(&data)
            .map_err(|e| format!("LOCAL_WRITE_FAILED: {e}"))
    })
    .await
    .map_err(|_| "LOCAL_WRITE_FAILED")?
}

#[tauri::command]
pub(crate) async fn local_resize(
    sessions: State<'_, Sessions>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let session = sessions.get(&session_id).ok_or(NOT_FOUND)?;
    spawn_blocking(move || {
        session
            .master
            .lock()
            .unwrap()
            .as_ref()
            .ok_or(NOT_FOUND)?
            .resize(size(cols, rows))
            .map_err(|e| format!("LOCAL_RESIZE_FAILED: {e}"))
    })
    .await
    .map_err(|_| "LOCAL_RESIZE_FAILED")?
}

#[tauri::command]
pub(crate) fn local_disconnect(sessions: State<'_, Sessions>, session_id: String) {
    if let Some(session) = sessions.get(&session_id) {
        let _ = session.stop.send(());
    }
}

#[cfg(test)]
mod tests;
