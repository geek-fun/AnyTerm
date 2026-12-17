use super::*;

#[cfg(windows)]
async fn lock_conpty() -> tokio::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await
}

#[cfg(not(windows))]
async fn lock_conpty() {}

struct SmokePty {
    writer: Option<Box<dyn Write + Send>>,
    master: Option<Box<dyn MasterPty + Send>>,
    output: mpsc::Receiver<Vec<u8>>,
    stop: mpsc::Sender<()>,
    exited: Arc<AtomicBool>,
    reap_thread: Option<std::thread::JoinHandle<()>>,
    read_thread: Option<std::thread::JoinHandle<()>>,
    buffer: String,
}

impl SmokePty {
    fn open(command: CommandBuilder) -> Self {
        let pair = native_pty_system().openpty(size(80, 24)).unwrap();
        let (reader, writer) = pty_io(&*pair.master).unwrap();
        let (wake_rx, wake_tx) = wake_pair().unwrap();
        let mut child = pair.slave.spawn_command(command).unwrap();
        drop(pair.slave);
        let (stop, cancel) = mpsc::channel();
        let (send, output) = mpsc::channel();
        let exited = Arc::new(AtomicBool::new(false));
        let reap_thread = std::thread::spawn({
            let exited = Arc::clone(&exited);
            move || {
                reap(&mut *child, cancel);
                exited.store(true, Ordering::Release);
                drop(wake_tx);
            }
        });
        let read_thread = std::thread::spawn({
            let exited = Arc::clone(&exited);
            move || {
                read_output(reader, wake_rx, &exited, |data| {
                    let _ = send.send(data.to_vec());
                });
            }
        });
        Self {
            writer: Some(writer),
            master: Some(pair.master),
            output,
            stop,
            exited,
            reap_thread: Some(reap_thread),
            read_thread: Some(read_thread),
            buffer: String::new(),
        }
    }

    fn resize(&self, cols: u16, rows: u16) {
        self.master
            .as_ref()
            .unwrap()
            .resize(size(cols, rows))
            .unwrap();
    }

    fn send(&mut self, bytes: &[u8]) {
        self.writer.as_mut().unwrap().write_all(bytes).unwrap();
    }

    fn expect(&mut self, text: &str) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !self.buffer.contains(text) {
            let bytes = self
                .output
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|error| {
                    panic!("waiting for {text:?}: {error}, got {:?}", self.buffer)
                });
            self.buffer.push_str(&String::from_utf8_lossy(&bytes));
            #[cfg(windows)]
            if let Some(start) = self.buffer.find("\x1b[6n") {
                // ConPTY inherits the cursor position from the connecting terminal.
                self.buffer.drain(start..start + "\x1b[6n".len());
                self.send(b"\x1b[1;1R");
            }
        }
        let end = self.buffer.find(text).unwrap() + text.len();
        self.buffer.drain(..end);
    }

    fn wait_for_exit(&self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.exited.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline, "shell did not exit");
            std::thread::sleep(POLL_INTERVAL);
        }
    }
}

impl Drop for SmokePty {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(reap_thread) = self.reap_thread.take() {
            let _ = reap_thread.join();
        }
        // Match Session::close_pty: close input pipe before ConPTY master so conhost unblocks,
        // then close master so the reader thread receives EOF cleanly.
        drop(self.writer.take());
        drop(self.master.take());
        if let Some(read_thread) = self.read_thread.take() {
            let _ = read_thread.join();
        }
    }
}

#[cfg(unix)]
#[tokio::test]
async fn unix_pty_delivers_resize_interrupt_and_eof() {
    let shell = if cfg!(target_os = "macos") {
        "zsh"
    } else {
        "bash"
    };
    let mut command = shells::command(shell).await.unwrap();
    // Keep developer and runner profiles from changing prompts and terminal settings.
    if shell == "zsh" {
        command.arg("-f");
    }
    let mut pty = SmokePty::open(command);
    pty.resize(91, 27);
    pty.send(b"stty size; printf 'PTY_%s\\n' READY; PS1='RETURN_'\"TO_PTY> \"\r");
    pty.expect("27 91");
    pty.expect("PTY_READY");
    pty.expect("RETURN_TO_PTY> ");

    pty.send(b"sh -c 'printf \"CHILD_%s\\n\" READY; exec sleep 30'\r");
    pty.expect("CHILD_READY");
    pty.send(b"\x03");
    pty.expect("RETURN_TO_PTY> ");
    pty.send(b"\x04");
    pty.wait_for_exit();
}

#[cfg(windows)]
#[tokio::test]
async fn conpty_runs_cmd_and_powershell() {
    let _guard = lock_conpty().await;
    let mut cmd = SmokePty::open(shells::command("cmd").await.unwrap());
    cmd.expect(">");
    cmd.resize(91, 27);
    cmd.send(b"echo PTY_CMD_^OK\r");
    cmd.expect("PTY_CMD_OK");
    cmd.send(b"exit\r");
    cmd.wait_for_exit();
    drop(cmd);

    let mut powershell = SmokePty::open(shells::command("powershell").await.unwrap());
    powershell.expect(">");
    powershell.resize(93, 28);
    powershell.send(b"Write-Output ('PTY_' + 'POWERSHELL_OK')\r");
    powershell.expect("PTY_POWERSHELL_OK");
    powershell.send(b"exit\r");
    powershell.wait_for_exit();
}

#[tokio::test]
async fn closing_the_terminal_reaps_the_shell() {
    let _guard = lock_conpty().await;
    let pty = SmokePty::open(shells::command("default").await.unwrap());
    pty.stop.send(()).unwrap();
    pty.wait_for_exit();
}

#[tokio::test]
async fn shutdown_waits_for_sessions_to_exit() {
    let _guard = lock_conpty().await;
    let pair = native_pty_system().openpty(size(80, 24)).unwrap();
    let (reader, writer) = pty_io(&*pair.master).unwrap();
    let (wake_rx, wake_tx) = wake_pair().unwrap();
    let mut child = pair
        .slave
        .spawn_command(shells::command("default").await.unwrap())
        .unwrap();
    drop(pair.slave);

    let (stop, stop_signal) = mpsc::channel();
    let closed = Arc::new((Mutex::new(false), Condvar::new()));
    let close_signal = CloseSignal(Arc::clone(&closed));
    let sessions = Sessions::default();
    let session = Arc::new(Session {
        master: Mutex::new(Some(pair.master)),
        writer: Mutex::new(Some(writer)),
        stop,
        recorder: Arc::new(Recorder::default()),
        closed,
    });
    sessions
        .0
        .lock()
        .unwrap()
        .insert("shutdown-test".into(), Arc::clone(&session));

    let exited = Arc::new(AtomicBool::new(false));
    let reader_done = Arc::new(AtomicBool::new(false));
    let read = std::thread::spawn({
        let exited = Arc::clone(&exited);
        let reader_done = Arc::clone(&reader_done);
        move || {
            read_output(reader, wake_rx, &exited, |_| {});
            reader_done.store(true, Ordering::Release);
        }
    });
    std::thread::spawn({
        let sessions = sessions.clone();
        let exited = Arc::clone(&exited);
        move || {
            let _close_signal = close_signal;
            reap(&mut *child, stop_signal);
            exited.store(true, Ordering::Release);
            drop(wake_tx);
            session.close_pty();
            sessions.0.lock().unwrap().remove("shutdown-test");
            let _ = read.join();
        }
    });

    sessions.shutdown();
    assert!(exited.load(Ordering::Acquire));
    assert!(reader_done.load(Ordering::Acquire));
    assert!(sessions.0.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[tokio::test]
async fn unix_reader_exits_promptly_when_background_child_keeps_slave_open() {
    let mut command = shells::command("bash")
        .await
        .or(shells::command("zsh").await)
        .unwrap();
    command.args(["-c", "sleep 5 &"]);
    let pair = native_pty_system().openpty(size(80, 24)).unwrap();
    let (reader, _writer) = pty_io(&*pair.master).unwrap();
    let (wake_rx, wake_tx) = wake_pair().unwrap();
    let mut child = pair.slave.spawn_command(command).unwrap();
    drop(pair.slave);

    let (_stop, stop_signal) = mpsc::channel();
    let exited = Arc::new(AtomicBool::new(false));
    let reader_thread = std::thread::spawn({
        let exited = Arc::clone(&exited);
        move || {
            read_output(reader, wake_rx, &exited, |_| {});
        }
    });

    let started = Instant::now();
    reap(&mut *child, stop_signal);
    exited.store(true, Ordering::Release);
    drop(wake_tx);
    reader_thread.join().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "reader waited on background child: {:?}",
        started.elapsed()
    );
}

#[cfg(windows)]
#[tokio::test]
async fn discovers_and_opens_a_newly_imported_wsl_distribution() {
    let _guard = lock_conpty().await;
    let Some(rootfs) = std::env::var_os("ANYTERM_WSL_TEST_ROOTFS") else {
        return;
    };
    let directory = tempfile::tempdir().unwrap();
    let name = format!("AnyTerm-CI-{}", uuid::Uuid::new_v4().simple());
    let id = format!("wsl:{name}");
    assert!(shells::command(&id).await.is_err());

    let output = tokio::process::Command::new("wsl.exe")
        .args(["--import", &name])
        .arg(directory.path())
        .arg(rootfs)
        .args(["--version", "2"])
        .output()
        .await
        .unwrap();
    assert!(
        output.status.success(),
        "Could not import WSL fixture: {output:?}"
    );
    struct Distribution(String);
    impl Drop for Distribution {
        fn drop(&mut self) {
            let _ = std::process::Command::new("wsl.exe")
                .args(["--unregister", &self.0])
                .output();
        }
    }
    let _distribution = Distribution(name);

    let mut pty = SmokePty::open(shells::command(&id).await.unwrap());
    pty.expect("#");
    pty.resize(95, 29);
    pty.send(b"printf 'PTY_%s\\n' WSL_OK\r");
    pty.expect("PTY_WSL_OK");
    pty.send(b"exit\r");
    pty.wait_for_exit();
}
