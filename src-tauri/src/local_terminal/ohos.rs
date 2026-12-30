//! Use the SDK's POSIX PTY API. The portable-pty Unix backend depends on
//! host-specific account discovery and nix terminal definitions.
use std::{
    fs::File,
    io,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    process::{Child, Command},
};

const SHELL: &str = "/system/bin/sh";

#[derive(serde::Serialize)]
pub(crate) struct Shell {
    id: &'static str,
    name: &'static str,
}

pub(crate) async fn list() -> Result<Vec<Shell>, String> {
    // The app can execute the SDK shell even when stat on /system/bin is denied.
    Ok(vec![Shell {
        id: "default",
        name: "sh",
    }])
}

pub(crate) async fn command(id: &str) -> Result<Command, String> {
    if id != "default" {
        return Err("LOCAL_SHELL_NOT_FOUND".into());
    }
    let mut command = shell().map_err(|e| e.to_string())?;
    command.arg("-i");
    Ok(command)
}

pub(super) const HOME: &str = "/data/storage/el2/base/files/terminal";

pub(super) fn shell() -> io::Result<Command> {
    let home = std::path::Path::new(HOME);
    std::fs::create_dir_all(home)?;
    let mut command = Command::new(SHELL);
    command
        .current_dir(home)
        .env_clear()
        .env("PATH", "/system/bin")
        .env("HOME", home)
        .env("SHELL", SHELL)
        .env("TERM", "xterm-256color")
        .env("COLORTERM", "truecolor")
        .env("LANG", "C.UTF-8");
    Ok(command)
}

pub(super) enum Master {
    Native(File),
    Embedded(super::embedded::Input),
}
pub(super) struct Slave(File);

pub(super) struct Pair {
    pub master: Box<Master>,
    pub slave: Slave,
}

pub(super) fn size(cols: u16, rows: u16) -> libc::winsize {
    libc::winsize {
        ws_col: cols.max(1),
        ws_row: rows.max(1),
        ws_xpixel: 0,
        ws_ypixel: 0,
    }
}

pub(super) fn openpty(size: libc::winsize) -> io::Result<Pair> {
    let (mut master, mut slave) = (-1, -1);
    // The SDK returns two owned descriptors on success only.
    if unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null(),
            &size,
        )
    } < 0
    {
        return Err(io::Error::last_os_error());
    }
    let pair = unsafe {
        Pair {
            master: Box::new(Master::Native(File::from_raw_fd(master))),
            slave: Slave(File::from_raw_fd(slave)),
        }
    };
    for fd in [master, slave] {
        if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(pair)
}

pub(super) fn pty_io(master: &Master) -> io::Result<(File, Box<dyn io::Write + Send>)> {
    let Master::Native(file) = master else {
        return Err(io::Error::other("Expected a PTY"));
    };
    Ok((file.try_clone()?, Box::new(file.try_clone()?)))
}

impl Master {
    pub(super) fn resize(&self, size: libc::winsize) -> io::Result<()> {
        let file = match self {
            Self::Native(file) => file,
            Self::Embedded(input) => return input.resize(size.ws_col, size.ws_row),
        };
        if unsafe { libc::ioctl(file.as_raw_fd(), libc::TIOCSWINSZ, &size) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Slave {
    pub(super) fn spawn_command(&self, mut command: Command) -> io::Result<Box<Child>> {
        command
            .stdin(self.0.try_clone()?)
            .stdout(self.0.try_clone()?)
            .stderr(self.0.try_clone()?);
        // Only async-signal-safe operations are permitted between fork and exec.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        command.spawn().map(Box::new)
    }
}
