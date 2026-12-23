use super::*;

struct SmokePty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    output: mpsc::Receiver<Vec<u8>>,
    stop: mpsc::Sender<()>,
    exited: Arc<AtomicBool>,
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
        std::thread::spawn({
            let exited = Arc::clone(&exited);
            move || {
                reap(&mut *child, cancel);
                exited.store(true, Ordering::Release);
                drop(wake_tx);
            }
        });
        std::thread::spawn({
            let exited = Arc::clone(&exited);
            move || {
                read_output(reader, wake_rx, &exited, |data| {
                    let _ = send.send(data.to_vec());
                });
            }
        });
        Self {
            master: pair.master,
            writer,
            output,
            stop,
            exited,
            buffer: String::new(),
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        self.writer.write_all(bytes).unwrap();
    }

    fn expect(&mut self, text: &str) {
        self.expect_with_timeout(text, Duration::from_secs(20));
    }

    fn expect_with_timeout(&mut self, text: &str, timeout: Duration) {
        let deadline = Instant::now() + timeout;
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
    pty.master.resize(size(91, 27)).unwrap();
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
    let mut cmd = SmokePty::open(shells::command("cmd").await.unwrap());
    cmd.expect(">");
    cmd.master.resize(size(91, 27)).unwrap();
    cmd.send(b"echo PTY_CMD_^OK\r");
    cmd.expect("PTY_CMD_OK");
    cmd.send(b"exit\r");
    cmd.wait_for_exit();

    // A runner profile can customize the prompt or block on startup. Use a
    // deterministic interactive prompt and allow for cold Windows PowerShell startup.
    let mut command = shells::command("powershell").await.unwrap();
    command.args([
        "-NoLogo",
        "-NoProfile",
        "-NoExit",
        "-Command",
        "function global:prompt { 'PTY_PS_READY> ' }",
    ]);
    let mut powershell = SmokePty::open(command);
    powershell.expect_with_timeout("PTY_PS_READY>", Duration::from_secs(60));
    powershell.master.resize(size(93, 28)).unwrap();
    powershell.send(b"Write-Output ('PTY_' + 'POWERSHELL_OK')\r");
    powershell.expect("PTY_POWERSHELL_OK");
    powershell.send(b"exit\r");
    powershell.wait_for_exit();
}

#[tokio::test]
async fn closing_the_terminal_reaps_the_shell() {
    let pty = SmokePty::open(shells::command("default").await.unwrap());
    pty.stop.send(()).unwrap();
    pty.wait_for_exit();
}

#[tokio::test]
async fn shutdown_waits_for_sessions_to_exit() {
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
        output: crate::terminal_context::Output::default(),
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
#[test]
fn unix_reader_exits_promptly_when_background_child_keeps_slave_open() {
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", "trap '' HUP; sleep 5 &"]);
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

    reap(&mut *child, stop_signal);
    // The reader's shutdown deadline starts when the shell exits, excluding shell startup.
    let started = Instant::now();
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
    pty.master.resize(size(95, 29)).unwrap();
    pty.send(b"printf 'PTY_%s\\n' WSL_OK\r");
    pty.expect("PTY_WSL_OK");
    pty.send(b"exit\r");
    pty.wait_for_exit();
}

#[tokio::test]
async fn command_pipes_keep_a_bounded_tail() {
    let mut stream = vec![b'x'; 2 * 1024 * 1024];
    stream.extend_from_slice(b"\nTOKEN=fixture\nlast line");
    let output = terminal_context::Output::default();
    drain_command_output(stream.as_slice(), &output)
        .await
        .unwrap();
    let tail = output.excerpt();
    assert!(tail.len() <= 12 * 1024);
    assert!(tail.ends_with("TOKEN=[redacted]\nlast line"));
}
