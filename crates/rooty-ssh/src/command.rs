//! The shared SSH command builder (research R1, R29): every `ssh` Rooty runs — sessions,
//! metric probes, `ssh -G`, the version check — is built here, so the Flatpak prefix and the
//! config file choice are applied in one place. Keep-alive injection (FR-017j) is added with
//! sessions (T090).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where Rooty runs, as far as starting `ssh` is concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sandbox {
    /// Run `ssh` directly.
    None,
    /// Inside Flatpak: run the host's `ssh` through `flatpak-spawn --host` (FR-015a).
    Flatpak,
}

impl Sandbox {
    /// Detects Flatpak by its marker file.
    #[must_use]
    pub fn current() -> Self {
        if Path::new("/.flatpak-info").exists() {
            Self::Flatpak
        } else {
            Self::None
        }
    }
}

/// An `ssh` invocation being built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshCommand {
    sandbox: Sandbox,
    program: PathBuf,
    args: Vec<OsString>,
}

impl SshCommand {
    /// `ssh` (found on `PATH`, or the host's in Flatpak).
    #[must_use]
    pub fn new(sandbox: Sandbox) -> Self {
        Self {
            sandbox,
            program: PathBuf::from("ssh"),
            args: Vec::new(),
        }
    }

    /// Uses a specific `ssh` binary.
    #[must_use]
    pub fn program(mut self, program: impl Into<PathBuf>) -> Self {
        self.program = program.into();
        self
    }

    /// `-F <file>`: the config file the user chose (FR-001).
    #[must_use]
    pub fn config_file(self, file: &Path) -> Self {
        self.arg("-F").arg(file)
    }

    /// Adds one argument.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// `ssh -G <alias>`: prints the effective settings without connecting.
    #[must_use]
    pub fn print_config(self, alias: &str) -> Self {
        self.arg("-G").arg(alias)
    }

    /// Program and arguments, including any sandbox prefix.
    #[must_use]
    pub fn argv(&self) -> (OsString, Vec<OsString>) {
        match self.sandbox {
            Sandbox::None => (self.program.clone().into_os_string(), self.args.clone()),
            Sandbox::Flatpak => {
                let mut args = vec![
                    OsString::from("--host"),
                    self.program.clone().into_os_string(),
                ];
                args.extend(self.args.iter().cloned());
                (OsString::from("flatpak-spawn"), args)
            }
        }
    }

    /// A [`Command`] ready to spawn (stdin is not set up here).
    #[must_use]
    pub fn to_command(&self) -> Command {
        let (program, args) = self.argv();
        let mut c = Command::new(program);
        c.args(args);
        c
    }
}
