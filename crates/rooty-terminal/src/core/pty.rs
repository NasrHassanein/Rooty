//! A process in a pseudo-terminal (research R4: `portable-pty`, `ConPTY` on Windows). Output is
//! read on a thread and delivered through a channel; the caller feeds it to the emulator and
//! writes the emulator's replies back (`ConPTY` waits for the cursor-position reply before it
//! forwards any output, ADR 0002).

use std::ffi::OsString;
use std::io::{self, Read as _, Write as _};
use std::sync::mpsc;

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// Terminal size in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    /// Columns.
    pub cols: u16,
    /// Rows.
    pub rows: u16,
}

impl Size {
    fn pty(self) -> PtySize {
        PtySize {
            rows: self.rows,
            cols: self.cols,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

/// What to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spawn {
    /// Program.
    pub program: OsString,
    /// Arguments.
    pub args: Vec<OsString>,
    /// Extra environment.
    pub env: Vec<(OsString, OsString)>,
    /// Send SIGUSR1 to the child after a resize (Flatpak wrapper, ADR 0007).
    pub resize_signal: bool,
}

impl Spawn {
    /// From the shared `ssh` builder.
    #[must_use]
    pub fn from_ssh(cmd: &rooty_ssh::command::SshCommand) -> Self {
        let (program, args) = cmd.argv();
        Self {
            program,
            args,
            env: cmd.envs().to_vec(),
            resize_signal: cmd.resize_signal(),
        }
    }
}

/// A running process in a PTY.
pub struct Pty {
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn io::Write + Send>,
    child: Box<dyn Child + Send + Sync>,
    output: mpsc::Receiver<Vec<u8>>,
    resize_signal: bool,
}

impl std::fmt::Debug for Pty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pty")
            .field("pid", &self.child.process_id())
            .finish_non_exhaustive()
    }
}

fn other(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

impl Pty {
    /// Starts `spawn` in a new PTY of `size`, with `TERM=xterm-256color`.
    ///
    /// # Errors
    /// The PTY could not be opened or the program not started.
    pub fn spawn(spawn: &Spawn, size: Size) -> io::Result<Self> {
        let pair = native_pty_system().openpty(size.pty()).map_err(other)?;
        let mut cmd = CommandBuilder::new(&spawn.program);
        cmd.args(&spawn.args);
        cmd.env("TERM", "xterm-256color");
        for (k, v) in &spawn.env {
            cmd.env(k, v);
        }
        let child = pair.slave.spawn_command(cmd).map_err(other)?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(other)?;
        let writer = pair.master.take_writer().map_err(other)?;
        let (tx, output) = mpsc::channel();
        std::thread::Builder::new()
            .name("pty-reader".into())
            .spawn(move || {
                let mut buf = vec![0u8; 16 * 1024];
                while let Ok(n) = reader.read(&mut buf) {
                    if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            master: pair.master,
            writer,
            child,
            output,
            resize_signal: spawn.resize_signal,
        })
    }

    /// Output chunks; the channel closes when the PTY reaches end of file.
    #[must_use]
    pub fn output(&self) -> &mpsc::Receiver<Vec<u8>> {
        &self.output
    }

    /// Sends input (keys, paste, terminal replies).
    ///
    /// # Errors
    /// Writing to the PTY failed (the process ended).
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.writer.write_all(bytes)?;
        self.writer.flush()
    }

    /// Resizes the PTY (and signals the Flatpak wrapper).
    ///
    /// # Errors
    /// The resize failed.
    pub fn resize(&mut self, size: Size) -> io::Result<()> {
        self.master.resize(size.pty()).map_err(other)?;
        if self.resize_signal
            && let Some(pid) = self.child.process_id()
        {
            // No signal API without `unsafe`; `kill` is always present where Flatpak is.
            let _ = std::process::Command::new("kill")
                .arg("-USR1")
                .arg(pid.to_string())
                .status();
        }
        Ok(())
    }

    /// The exit code once the process has ended.
    ///
    /// # Errors
    /// The status could not be read.
    pub fn try_wait(&mut self) -> io::Result<Option<u32>> {
        Ok(self.child.try_wait()?.map(|s| s.exit_code()))
    }

    /// Ends the process (closing a tab).
    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }
}
