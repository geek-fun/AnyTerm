//! Some application sandboxes expose neither PTYs nor an executable shell.
//! Keep xterm, recording, session ownership and cancellation on the same IPC path.
use super::{
    pending_input::PendingInput, shells, terminal_context, AppHandle, Channel, CloseSignal, Engine,
    Master, Recorder, Session, Sessions, POLL_INTERVAL, STANDARD,
};
use bashkit::{
    terminal::{Terminal, TerminalSize, TerminalStatus},
    Bash, BashBuilder, ExecutionLimits,
};
use std::{
    io::{self, Write},
    sync::{mpsc, Arc, Condvar, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::{mpsc as queue, watch};

pub(super) fn unavailable(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::PermissionDenied | io::ErrorKind::NotFound | io::ErrorKind::Unsupported
    )
}

fn builder(deadline: Duration) -> BashBuilder {
    // Expose only the app's terminal directory. Never mount the vault, profile
    // store or the user's documents into this interpreter.
    Bash::builder()
        .username("anyterm")
        .hostname("localhost")
        .env("TERM", "xterm-256color")
        .env("HOME", "/workspace")
        .cwd("/workspace")
        .mount_real_readwrite_at(shells::HOME, "/workspace")
        .limits(
            ExecutionLimits::new()
                .timeout(deadline)
                .max_stdout_bytes(2 * 1024 * 1024)
                .max_stderr_bytes(512 * 1024),
        )
}

enum Event {
    Data(PendingInput),
    Resize(TerminalSize),
}

#[derive(Clone)]
pub(super) struct Input(queue::Sender<Event>);

impl Input {
    pub(super) fn resize(&self, cols: u16, rows: u16) -> io::Result<()> {
        self.send(Event::Resize(TerminalSize::new(rows, cols)))
    }

    fn send(&self, event: Event) -> io::Result<()> {
        // local_write and local_resize run on the blocking pool. Backpressure
        // here keeps paste chunks ordered without growing an unbounded queue.
        self.0
            .blocking_send(event)
            .map_err(|_| io::ErrorKind::BrokenPipe.into())
    }
}

impl Write for Input {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.is_empty() {
            return Ok(0);
        }
        let count = data.len().min(16 * 1024);
        let (ack, result) = mpsc::sync_channel(1);
        self.send(Event::Data(PendingInput(data[..count].to_vec(), ack)))?;
        // Write::write_all retries a partial write. Never discard the tail of a
        // paste or substitute an interrupt if the terminal input buffer fills.
        result.recv().map_err(|_| io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn open(
    app: AppHandle,
    sessions: Sessions,
    id: String,
    cols: u16,
    rows: u16,
    channel: Channel<Option<String>>,
) -> Result<(), String> {
    let mut terminal = Terminal::with_size(
        builder(Duration::from_secs(120)),
        TerminalSize::new(rows, cols),
    );
    let (input, mut events) = queue::channel(32);
    let (stop, stopping) = mpsc::channel();
    let closed = Arc::new((Mutex::new(false), Condvar::new()));
    let close_signal = CloseSignal(Arc::clone(&closed));
    let input = Input(input);
    let session = Arc::new(Session {
        master: Mutex::new(Some(Box::new(Master::Embedded(input.clone())))),
        writer: Mutex::new(Some(Box::new(input))),
        stop,
        output: terminal_context::Output::default(),
        recorder: Arc::new(Recorder::default()),
        closed,
    });
    sessions.reserve(id.clone(), session.clone())?;
    tauri::async_runtime::spawn(async move {
        let mut idle = false;
        let mut pending = None;
        let mut tick = tokio::time::interval(POLL_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            let mut done = false;
            tokio::select! {
                _ = tick.tick() => {
                    if !matches!(stopping.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                        break;
                    }
                }
                event = events.recv(), if pending.is_none() => {
                    match event {
                        Some(Event::Data(chunk)) => pending = Some(chunk),
                        Some(Event::Resize(size)) => terminal.resize(size),
                        None => break,
                    }
                    idle = false;
                }
                status = terminal.run_until_idle(), if !idle => {
                    idle = true;
                    terminal.take_transcript();
                    done = matches!(status, TerminalStatus::Exited(_));
                }
            }
            if !done {
                if let Some(chunk) = pending.take() {
                    pending = chunk.submit(|bytes| terminal.send(bytes));
                    idle = false;
                }
            }
            let bytes = terminal.take_output();
            if !bytes.is_empty() {
                session.output.append(&bytes);
                session.recorder.output(&app, &id, &bytes);
                if channel.send(Some(STANDARD.encode(&bytes))).is_err() {
                    break;
                }
            }
            if done {
                break;
            }
        }
        // Wake a blocked writer before close_pty takes its mutex.
        drop(pending);
        drop(events);
        session.close_pty();
        sessions.remove(&id);
        session.recorder.close(&app, &id).await;
        drop(close_signal);
        let _ = channel.send(None);
    });
    Ok(())
}

pub(super) async fn execute(
    command: &str,
    cancel: &watch::Receiver<bool>,
    timeout_secs: u64,
    redact_secrets: bool,
) -> Result<(String, Option<u32>, u64), String> {
    let started = Instant::now();
    let deadline = Duration::from_secs(timeout_secs.clamp(5, 120));
    let mut interpreter = builder(deadline).build();
    let mut cancelled = cancel.clone();
    let result = tokio::select! {
        biased;
        _ = cancelled.wait_for(|v| *v) => return Err("cancelled".into()),
        result = tokio::time::timeout(deadline, interpreter.exec(command)) => result
            .map_err(|_| format!("Local command timed out after {}s", deadline.as_secs()))?
            .map_err(|e| e.to_string())?,
    };
    let output = terminal_context::Output::default();
    output.append(result.stdout.as_bytes());
    output.append(result.stderr.as_bytes());
    Ok((
        output.excerpt_with_options(None, redact_secrets),
        u32::try_from(result.exit_code).ok(),
        started.elapsed().as_millis() as u64,
    ))
}
