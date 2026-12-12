//! The shared SSH command builder (research R1, R23, R29): every `ssh` Rooty runs (sessions,
//! metric probes, `ssh -G`, the version check) is built here, so the Flatpak prefix, the
//! config file choice, environment and keep-alive rules are applied in one place.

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

/// Keep-alive values Rooty adds when the host sets none (FR-017j, research R23): a dead
/// connection ends `ssh` within about 12 s.
pub const KEEPALIVE_INTERVAL: u32 = 3;
/// See [`KEEPALIVE_INTERVAL`].
pub const KEEPALIVE_COUNT_MAX: u32 = 3;

/// Seconds a probe may take to connect.
pub const PROBE_CONNECT_TIMEOUT: u32 = 10;

/// Whether Rooty adds keep-alives: only when the effective `ServerAliveInterval` is unset or
/// 0. Values the user set are never overridden.
#[must_use]
pub fn needs_keepalive(server_alive_interval: Option<u32>) -> bool {
    matches!(server_alive_interval, None | Some(0))
}

/// An `ssh` invocation being built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshCommand {
    sandbox: Sandbox,
    program: PathBuf,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    unset: Vec<OsString>,
    resize_wrapper: bool,
}

/// Host-side wrapper that turns SIGUSR1 into SIGWINCH for `ssh` (ADR 0007): `flatpak-spawn`
/// does not forward SIGWINCH and the host `ssh` is not in the PTY's foreground group.
pub const FLATPAK_RESIZE_WRAPPER: &str = "exec 3<&0; prog=$1; shift; trap \"kill -WINCH \\$pid\" USR1; \"$prog\" \"$@\" <&3 & pid=$!; while :; do wait $pid; rc=$?; kill -0 $pid 2>/dev/null || exit $rc; done";

impl SshCommand {
    /// `ssh` (found on `PATH`, or the host's in Flatpak).
    #[must_use]
    pub fn new(sandbox: Sandbox) -> Self {
        Self {
            sandbox,
            program: PathBuf::from("ssh"),
            args: Vec::new(),
            env: Vec::new(),
            unset: Vec::new(),
            resize_wrapper: false,
        }
    }

    /// Uses a specific `ssh` binary (the custom-path setting, or the one discovery found).
    #[must_use]
    pub fn program(mut self, program: impl Into<PathBuf>) -> Self {
        self.program = program.into();
        self
    }

    /// `-F <file>`: the config file the user chose (FR-001). Note that `-F` makes `ssh`
    /// skip the system-wide config; use [`Self::config_choice`] to pass it only when needed.
    #[must_use]
    pub fn config_file(self, file: &Path) -> Self {
        self.arg("-F").arg(file)
    }

    /// `-F <file>` only when `file` is not the default `default` (`~/.ssh/config`), so the
    /// default keeps `ssh`'s normal behaviour, system-wide config included.
    #[must_use]
    pub fn config_choice(self, file: &Path, default: &Path) -> Self {
        if file == default {
            self
        } else {
            self.config_file(file)
        }
    }

    /// Adds one argument.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<OsString>) -> Self {
        self.args.push(arg.into());
        self
    }

    /// `-o Key=Value`.
    #[must_use]
    pub fn option(self, key: &str, value: impl std::fmt::Display) -> Self {
        self.arg("-o").arg(format!("{key}={value}"))
    }

    /// Sets an environment variable for `ssh` (forwarded explicitly in Flatpak).
    #[must_use]
    pub fn env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }

    /// Removes an inherited environment variable for `ssh` (in Flatpak through `env -u`).
    #[must_use]
    pub fn env_remove(mut self, key: impl Into<OsString>) -> Self {
        self.unset.push(key.into());
        self
    }

    /// `ssh -G <alias>`: prints the effective settings without connecting.
    #[must_use]
    pub fn print_config(self, alias: &str) -> Self {
        self.arg("-G").arg("--").arg(alias)
    }

    /// `ssh -V`: the version check (FR-015a).
    #[must_use]
    pub fn version(self) -> Self {
        self.arg("-V")
    }

    /// An interactive session to `alias` (FR-015). `server_alive_interval` is the host's
    /// effective value: keep-alives are added only when it is unset or 0 (FR-017j).
    #[must_use]
    pub fn session(self, alias: &str, server_alive_interval: Option<u32>) -> Self {
        let me = if needs_keepalive(server_alive_interval) {
            self.option("ServerAliveInterval", KEEPALIVE_INTERVAL)
                .option("ServerAliveCountMax", KEEPALIVE_COUNT_MAX)
        } else {
            self
        };
        me.arg("--").arg(alias)
    }

    /// A metric probe (research R1, contracts/metrics-probe.md): no terminal, never a prompt
    /// (`BatchMode`, and no askpass helper even if the user's environment names one, FR-023),
    /// unknown keys refused unless the host's own config relaxes checking (`relaxed`,
    /// FR-016c), 10 s to connect. The script goes to stdin.
    #[must_use]
    pub fn probe(self, alias: &str, relaxed: bool) -> Self {
        let me = self
            .env_remove("SSH_ASKPASS")
            .env_remove("SSH_ASKPASS_REQUIRE")
            .arg("-T")
            .option("BatchMode", "yes");
        let me = if relaxed {
            me
        } else {
            me.option("StrictHostKeyChecking", "yes")
        };
        me.option("ConnectTimeout", PROBE_CONNECT_TIMEOUT)
            .arg("--")
            .arg(alias)
            .arg("sh")
            .arg("-s")
    }

    /// For sessions in a PTY: in Flatpak, run `ssh` inside the resize wrapper; the caller then
    /// sends SIGUSR1 to the child after every resize (see [`Self::resize_signal`]).
    #[must_use]
    pub fn forward_resize(mut self) -> Self {
        self.resize_wrapper = true;
        self
    }

    /// Whether the caller must signal the child (SIGUSR1) after a PTY resize.
    #[must_use]
    pub fn resize_signal(&self) -> bool {
        self.resize_wrapper && self.sandbox == Sandbox::Flatpak
    }

    /// Environment set for `ssh`.
    #[must_use]
    pub fn envs(&self) -> &[(OsString, OsString)] {
        &self.env
    }

    /// Program and arguments, including any sandbox prefix. In Flatpak the environment is
    /// passed as `--env=` arguments, because `flatpak-spawn --host` does not forward it.
    #[must_use]
    pub fn argv(&self) -> (OsString, Vec<OsString>) {
        match self.sandbox {
            Sandbox::None => (self.program.clone().into_os_string(), self.args.clone()),
            Sandbox::Flatpak => {
                let mut args = vec![OsString::from("--host")];
                for (k, v) in &self.env {
                    let mut e = OsString::from("--env=");
                    e.push(k);
                    e.push("=");
                    e.push(v);
                    args.push(e);
                }
                if !self.unset.is_empty() {
                    args.push("env".into());
                    for k in &self.unset {
                        args.push("-u".into());
                        args.push(k.clone());
                    }
                }
                if self.resize_wrapper {
                    // sh -c WRAPPER $0 $1=program $2...=ssh arguments
                    args.extend([
                        "sh".into(),
                        "-c".into(),
                        FLATPAK_RESIZE_WRAPPER.into(),
                        "rooty-ssh".into(),
                    ]);
                }
                args.push(self.program.clone().into_os_string());
                args.extend(self.args.iter().cloned());
                (OsString::from("flatpak-spawn"), args)
            }
        }
    }

    /// A [`Command`] ready to spawn (stdio is not set up here).
    #[must_use]
    pub fn to_command(&self) -> Command {
        let (program, args) = self.argv();
        let mut c = Command::new(program);
        c.args(args);
        if self.sandbox == Sandbox::None {
            c.envs(self.env.iter().map(|(k, v)| (k, v)));
            for k in &self.unset {
                c.env_remove(k);
            }
        }
        c
    }
}
