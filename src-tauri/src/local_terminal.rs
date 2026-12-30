#[cfg(target_env = "ohos")]
mod embedded;
#[cfg(any(test, target_env = "ohos"))]
mod pending_input;
#[cfg(not(target_env = "ohos"))]
mod shells;
#[cfg(target_env = "ohos")]
#[path = "local_terminal/ohos.rs"]
mod shells;

#[cfg(target_env = "ohos")]
use shells::{pty_io, size, Master};
#[cfg(target_env = "ohos")]
use std::process::{Child as ChildProcess, Command as CommandBuilder};
#[cfg(not(target_env = "ohos"))]
type Master = dyn MasterPty + Send;
#[cfg(not(target_env = "ohos"))]
type ChildProcess = dyn Child;

use base64::{engine::general_purpose::STANDARD, Engine};
#[cfg(not(target_env = "ohos"))]
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
#[cfg(unix)]
use std::io;
use std::{
    collections::{hash_map::Entry, HashMap},
    io::{Read, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{async_runtime::spawn_blocking, ipc::Channel, AppHandle, State};

use crate::{terminal_context, terminal_recording::Recorder};

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(2);
const NOT_FOUND: &str = "LOCAL_SESSION_NOT_FOUND";

struct CloseSignal(Arc<(Mutex<bool>, Condvar)>);

impl Drop for CloseSignal {
    fn drop(&mut self) {
        let (done, notify) = &*self.0;
        *done.lock().unwrap_or_else(|e| e.into_inner()) = true;
        notify.notify_all();
    }
}

struct Session {
    master: Mutex<Option<Box<Master>>>,
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    stop: mpsc::Sender<()>,
    output: terminal_context::Output,
    recorder: Arc<Recorder>,
    closed: Arc<(Mutex<bool>, Condvar)>,
}

impl Session {
    fn close_pty(&self) {
        // Close the input pipe before closing ConPTY so conhost does not stay blocked
        // waiting for an unanswered startup cursor-position report.
        let writer = self.writer.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(writer);
        // ConPTY must be closed before the reader gets EOF.
        let master = self.master.lock().unwrap_or_else(|e| e.into_inner()).take();
        drop(master);
    }
}

#[derive(Clone, Default)]
pub(crate) struct Sessions(Arc<Mutex<HashMap<String, Arc<Session>>>>);

impl Sessions {
    fn get(&self, id: &str) -> Option<Arc<Session>> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned()
    }

    fn reserve(&self, id: String, session: Arc<Session>) -> Result<(), String> {
        let mut registry = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Entry::Vacant(entry) = registry.entry(id) else {
            return Err("LOCAL_SESSION_ALREADY_CONNECTED".into());
        };
        entry.insert(session);
        Ok(())
    }

    fn remove(&self, id: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }

    pub(crate) fn recorder(&self, id: &str) -> Option<Arc<Recorder>> {
        self.get(id).map(|session| Arc::clone(&session.recorder))
    }

    pub(crate) fn output(&self, id: &str) -> Result<terminal_context::Output, String> {
        self.get(id)
            .map(|session| session.output.clone())
            .ok_or_else(|| NOT_FOUND.into())
    }

    pub(crate) fn shutdown(&self) {
        let pending: Vec<_> = {
            let sessions: Vec<_> = self
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .values()
                .cloned()
                .collect();
            sessions
                .into_iter()
                .map(|session| {
                    let _ = session.stop.send(());
                    Arc::clone(&session.closed)
                })
                .collect()
        };
        let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
        for closed in pending {
            let (done, notify) = &*closed;
            let mut finished = done.lock().unwrap_or_else(|e| e.into_inner());
            while !*finished {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return;
                }
                let (guard, timeout) = notify
                    .wait_timeout(finished, remaining)
                    .unwrap_or_else(|e| e.into_inner());
                finished = guard;
                if timeout.timed_out() {
                    return;
                }
            }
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

#[cfg(not(target_env = "ohos"))]
fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        // ConPTY takes signed 16-bit coordinates.
        cols: cols.clamp(1, i16::MAX as u16),
        rows: rows.clamp(1, i16::MAX as u16),
        pixel_width: 0,
        pixel_height: 0,
    }
}

#[cfg(all(unix, not(target_env = "ohos")))]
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

#[cfg(windows)]
struct WakeWriter;

#[cfg(unix)]
fn wake_pair() -> io::Result<(io::PipeReader, io::PipeWriter)> {
    io::pipe()
}

#[cfg(windows)]
fn wake_pair() -> Result<((), WakeWriter), String> {
    Ok(((), WakeWriter))
}

#[cfg(unix)]
fn read_output(
    mut reader: std::fs::File,
    wake: io::PipeReader,
    exited: &AtomicBool,
    mut output: impl FnMut(&[u8]),
) {
    use std::os::fd::AsRawFd;

    let mut buffer = [0; 8192];
    let mut fds = [
        libc::pollfd {
            fd: reader.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: wake.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    let mut drain_until = None;
    loop {
        // A background process can keep the slave open after the shell has exited.
        let (count, timeout) = if exited.load(Ordering::Acquire) {
            let deadline = drain_until.get_or_insert_with(|| Instant::now() + POLL_INTERVAL);
            if Instant::now() >= *deadline {
                break;
            }
            (1, 0)
        } else {
            (2, -1)
        };
        match unsafe { libc::poll(fds.as_mut_ptr(), count, timeout) } {
            result
                if result < 0
                    && io::Error::last_os_error().kind() == io::ErrorKind::Interrupted =>
            {
                continue
            }
            result if result <= 0 => break,
            _ => {}
        }
        if fds[0].revents == 0 {
            if !exited.load(Ordering::Acquire) {
                break;
            }
            continue;
        }
        match reader.read(&mut buffer) {
            Ok(count) if count > 0 => output(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            _ => break,
        }
    }
}

#[cfg(windows)]
fn read_output(
    mut reader: Box<dyn Read + Send>,
    _wake: (),
    _: &AtomicBool,
    mut output: impl FnMut(&[u8]),
) {
    let mut buffer = [0; 8192];
    while let Ok(count) = reader.read(&mut buffer) {
        if count == 0 {
            break;
        }
        output(&buffer[..count]);
    }
}

fn reap(child: &mut ChildProcess, stop: mpsc::Receiver<()>) {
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
    #[cfg(target_env = "ohos")]
    let pair = match shells::openpty(size(args.cols, args.rows)) {
        Ok(pair) => pair,
        Err(error) if embedded::unavailable(&error) => {
            return embedded::open(app, sessions, id, args.cols, args.rows, channel);
        }
        Err(error) => return Err(format!("LOCAL_TERMINAL_OPEN_FAILED: {error}")),
    };
    #[cfg(not(target_env = "ohos"))]
    let pair = native_pty_system()
        .openpty(size(args.cols, args.rows))
        .map_err(|e| format!("LOCAL_TERMINAL_OPEN_FAILED: {e}"))?;
    let (reader, writer) =
        pty_io(&*pair.master).map_err(|e| format!("LOCAL_TERMINAL_OPEN_FAILED: {e}"))?;
    let (wake_rx, wake_tx) = wake_pair().map_err(|e| format!("LOCAL_TERMINAL_OPEN_FAILED: {e}"))?;
    let (stop, stop_signal) = mpsc::channel();
    let closed = Arc::new((Mutex::new(false), Condvar::new()));
    let close_signal = CloseSignal(Arc::clone(&closed));
    let output = terminal_context::Output::default();
    let session = Arc::new(Session {
        master: Mutex::new(None),
        writer: Mutex::new(None),
        stop,
        output: output.clone(),
        recorder: Arc::new(Recorder::default()),
        closed,
    });
    // Reserve the ID and allow disconnect or shutdown to queue a stop during process creation.
    sessions.reserve(id.clone(), Arc::clone(&session))?;
    let child = pair.slave.spawn_command(command);
    drop(pair.slave);
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            drop(writer);
            drop(pair.master);
            sessions.remove(&id);
            #[cfg(target_env = "ohos")]
            if embedded::unavailable(&error) {
                return embedded::open(app, sessions, id, args.cols, args.rows, channel);
            }
            return Err(format!("LOCAL_TERMINAL_OPEN_FAILED: {error}"));
        }
    };
    *session.master.lock().unwrap_or_else(|e| e.into_inner()) = Some(pair.master);
    *session.writer.lock().unwrap_or_else(|e| e.into_inner()) = Some(writer);

    let exited = Arc::new(AtomicBool::new(false));
    let read = spawn_blocking({
        let exited = Arc::clone(&exited);
        let app = app.clone();
        let id = id.clone();
        let channel = channel.clone();
        let recorder = Arc::clone(&session.recorder);
        let output = session.output.clone();
        let stop = session.stop.clone();
        move || {
            let mut channel_open = true;
            read_output(reader, wake_rx, &exited, |data| {
                output.append(data);
                recorder.output(&app, &id, data);
                if channel_open && channel.send(Some(STANDARD.encode(data))).is_err() {
                    channel_open = false;
                    let _ = stop.send(());
                }
            });
        }
    });
    tauri::async_runtime::spawn(async move {
        let close_signal = close_signal;
        let recorder = Arc::clone(&session.recorder);
        let reaped_id = id.clone();
        let _ = spawn_blocking(move || {
            reap(&mut *child, stop_signal);
            exited.store(true, Ordering::Release);
            drop(wake_tx);
            session.close_pty();
            sessions.remove(&reaped_id);
        })
        .await;
        let _ = read.await;
        recorder.close(&app, &id).await;
        drop(close_signal);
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
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
            .ok_or(NOT_FOUND)?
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
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .ok_or(NOT_FOUND)?
            .resize(size(cols, rows))
            .map_err(|e| format!("LOCAL_RESIZE_FAILED: {e}"))
    })
    .await
    .map_err(|_| "LOCAL_RESIZE_FAILED")?
}

#[tauri::command]
pub(crate) async fn local_disconnect(
    sessions: State<'_, Sessions>,
    runtime: State<'_, crate::agent::Runtime>,
    session_id: String,
) -> Result<(), String> {
    runtime.cancel(&session_id);
    if let Some(session) = sessions.get(&session_id) {
        let _ = session.stop.send(());
    }
    Ok(())
}

/// Execute a single non-interactive command in an isolated local subprocess,
/// honoring cooperative cancellation, timeout, bounded output, and redaction.
pub(crate) async fn exec_local_command(
    command: &str,
    cancel: &tokio::sync::watch::Receiver<bool>,
    timeout_secs: u64,
    redact_secrets: bool,
) -> Result<(String, Option<u32>, u64), String> {
    if *cancel.borrow() {
        return Err("cancelled".into());
    }
    let started = Instant::now();
    let mut cmd = {
        #[cfg(windows)]
        {
            let mut c = tokio::process::Command::new("cmd");
            c.args(["/C", command]);
            c
        }
        #[cfg(not(windows))]
        {
            #[cfg(target_env = "ohos")]
            let mut c = tokio::process::Command::from(shells::shell().map_err(|e| e.to_string())?);
            #[cfg(not(target_env = "ohos"))]
            let mut c = tokio::process::Command::new("/bin/sh");
            c.args(["-c", command]);
            c
        }
    };
    cmd.stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);

    let mut child = match cmd.spawn() {
        Ok(child) => child,
        #[cfg(target_env = "ohos")]
        Err(error) if embedded::unavailable(&error) => {
            return embedded::execute(command, cancel, timeout_secs, redact_secrets).await;
        }
        Err(error) => return Err(format!("Failed to spawn local shell command: {error}")),
    };
    let mut cancel_rx = cancel.clone();
    let deadline = Duration::from_secs(timeout_secs.clamp(5, 120));

    let stdout = child.stdout.take().ok_or("Missing command stdout")?;
    let stderr = child.stderr.take().ok_or("Missing command stderr")?;
    let output = terminal_context::Output::default();
    let drain = async {
        let (status, _, _) = tokio::try_join!(
            child.wait(),
            drain_command_output(stdout, &output),
            drain_command_output(stderr, &output),
        )?;
        Ok::<_, std::io::Error>(status)
    };
    let status = tokio::select! {
        biased;
        _ = cancel_rx.wait_for(|v| *v) => return Err("cancelled".into()),
        res = tokio::time::timeout(deadline, drain) => res
            .map_err(|_| format!("Local command timed out after {}s", deadline.as_secs()))?
            .map_err(|e| format!("Local command I/O error: {e}"))?,
    };
    let elapsed_ms = started.elapsed().as_millis().min(u128::from(u64::MAX)) as u64;
    Ok((
        output.excerpt_with_options(None, redact_secrets),
        status.code().map(|c| c as u32),
        elapsed_ms,
    ))
}

async fn drain_command_output(
    mut pipe: impl tokio::io::AsyncRead + Unpin,
    output: &terminal_context::Output,
) -> std::io::Result<()> {
    use tokio::io::AsyncReadExt;
    let mut chunk = [0; 8192];
    loop {
        let count = pipe.read(&mut chunk).await?;
        if count == 0 {
            return Ok(());
        }
        output.append(&chunk[..count]);
    }
}

#[cfg(test)]
mod tests;
