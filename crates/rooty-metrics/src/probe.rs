//! The probe: the script, running it through `ssh`, and turning the result into a state
//! (contracts/metrics-probe.md, FR-021, FR-023, FR-016b, FR-016c).
//!
//! [`run`] is the only blocking part. It is meant for a background executor and needs no async
//! runtime: reader threads, a polled wait and a kill at the deadline.

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use rooty_ssh::command::SshCommand;
use rooty_ssh::host_keys::{Diagnosis, FailedHop, diagnose, failed_hop};
use rooty_sshconfig::HostKeyPolicy;

use crate::parse::parse;
use crate::registry::MetricKind;
use crate::state::ProbeState;

/// The script run on the remote host (POSIX `sh`, read-only, about one second).
pub const SCRIPT: &str = include_str!("probe.sh");
/// A probe that has not finished after this long is killed: `Unreachable`.
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// At most this many bytes of stdout and of stderr are kept; the rest is read and dropped.
pub const MAX_OUTPUT: usize = 16 * 1024;

/// What a finished `ssh` left behind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Raw {
    /// Exit code; `None` when killed by a signal.
    pub exit: Option<i32>,
    /// Standard output, at most [`MAX_OUTPUT`] bytes.
    pub stdout: Vec<u8>,
    /// Standard error, at most [`MAX_OUTPUT`] bytes.
    pub stderr: Vec<u8>,
    /// The deadline passed and the process was killed.
    pub timed_out: bool,
}

/// A failed probe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// Which failure state this is (never `Ok`, `Pending`, `Stale` or `Disabled`).
    pub state: ProbeState,
    /// Why, in `ssh`'s words (the last line of its error output, or a fixed text).
    pub reason: String,
    /// For a connection failure, the hop that could not be reached (jump hosts, FR-022).
    pub hop: Option<FailedHop>,
}

/// The result of one probe.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// The metrics read; a metric that was missing or malformed is absent.
    Success(BTreeMap<MetricKind, f64>),
    /// The probe failed.
    Failure(Failure),
}

/// Whether the probe leaves host-key checking to the host's own configuration (FR-016c):
/// only `Strict` adds `StrictHostKeyChecking=yes`. A changed key is still `HostKeyChanged`
/// under every policy.
#[must_use]
pub fn relaxed(policy: HostKeyPolicy) -> bool {
    policy != HostKeyPolicy::Strict
}

impl Failure {
    /// The reason as shown: for a connection failure the unreachable hop is named
    /// (`127.0.0.1:2299: Connection refused`), otherwise `ssh`'s last line.
    #[must_use]
    pub fn describe(&self) -> String {
        match &self.hop {
            Some(FailedHop::Connect { host, port, reason }) => format!("{host}:{port}: {reason}"),
            Some(FailedHop::Resolve { host }) => format!("cannot resolve {host}"),
            Some(FailedHop::Forward { reason }) if self.reason.is_empty() => reason.clone(),
            Some(FailedHop::Forward { .. }) | None => self.reason.clone(),
        }
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn last_line(stderr: &str) -> String {
    stderr
        .lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or_default()
        .to_owned()
}

fn failure(state: ProbeState, reason: impl Into<String>, hop: Option<FailedHop>) -> Outcome {
    Outcome::Failure(Failure {
        state,
        reason: reason.into(),
        hop,
    })
}

/// Maps what `ssh` did to a state (the table in contracts/metrics-probe.md).
///
/// | Condition | State |
/// |-----------|-------|
/// | exit 0, valid output | success |
/// | exit 0 with `unsupported=1`, or invalid output | `Unavailable` |
/// | exit 255 with a changed key | `HostKeyChanged` |
/// | exit 255, host key verification failed | `HostKeyUntrusted` |
/// | exit 255, permission denied | `AuthRequired` |
/// | exit 255 otherwise, a kill or a time-out | `Unreachable` |
/// | any other exit code (the remote `sh` failed) | `Unavailable` |
#[must_use]
pub fn classify(raw: &Raw) -> Outcome {
    if raw.timed_out {
        return failure(ProbeState::Unreachable, "timed out", None);
    }
    let stderr = text(&raw.stderr);
    match raw.exit {
        None => failure(ProbeState::Unreachable, "ssh was terminated", None),
        Some(0) => match parse(&text(&raw.stdout)) {
            None => failure(ProbeState::Unavailable, "unexpected output", None),
            Some(p) if p.unsupported => failure(
                ProbeState::Unavailable,
                format!(
                    "not supported on {}",
                    p.os.as_deref().unwrap_or("this system")
                ),
                None,
            ),
            Some(p) => Outcome::Success(p.values),
        },
        Some(255) => {
            let state = match diagnose(&stderr) {
                Diagnosis::HostKeyChanged(_) => ProbeState::HostKeyChanged,
                Diagnosis::HostKeyNotTrusted => ProbeState::HostKeyUntrusted,
                Diagnosis::AuthRejected => ProbeState::AuthRequired,
                Diagnosis::Unreachable | Diagnosis::Other(_) => ProbeState::Unreachable,
            };
            failure(state, last_line(&stderr), failed_hop(&stderr))
        }
        Some(_) => failure(ProbeState::Unavailable, last_line(&stderr), None),
    }
}

/// Reads at most `MAX_OUTPUT` bytes and drains (drops) the rest so the child never blocks.
fn read_capped(mut from: impl Read) -> Vec<u8> {
    let mut kept = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        match from.read(&mut buf) {
            Ok(0) | Err(_) => return kept,
            Ok(n) => {
                let room = MAX_OUTPUT.saturating_sub(kept.len());
                kept.extend_from_slice(&buf[..n.min(room)]);
            }
        }
    }
}

/// Runs `command` with `script` on its standard input and waits at most `timeout`.
///
/// # Errors
/// When `ssh` cannot be started.
pub fn run(command: &SshCommand, script: &str, timeout: Duration) -> io::Result<Raw> {
    let mut child = command
        .to_command()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take();
    let script = script.to_owned();
    // The script is small, but never let a stuck pipe hold the caller.
    thread::spawn(move || {
        if let Some(mut s) = stdin.take() {
            let _ = s.write_all(script.as_bytes());
        }
    });
    let (tx_out, rx_out) = mpsc::channel();
    let (tx_err, rx_err) = mpsc::channel();
    if let Some(out) = child.stdout.take() {
        thread::spawn(move || {
            let _ = tx_out.send(read_capped(out));
        });
    }
    if let Some(err) = child.stderr.take() {
        thread::spawn(move || {
            let _ = tx_err.send(read_capped(err));
        });
    }
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            let _ = child.kill();
            break child.wait()?;
        }
        thread::sleep(Duration::from_millis(20));
    };
    // A grandchild (a `ProxyCommand`) may keep the pipes open: do not wait for it for long.
    let grace = Duration::from_secs(1);
    Ok(Raw {
        exit: status.code(),
        stdout: rx_out.recv_timeout(grace).unwrap_or_default(),
        stderr: rx_err.recv_timeout(grace).unwrap_or_default(),
        timed_out,
    })
}
