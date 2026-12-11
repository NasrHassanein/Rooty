//! Host details (FR-004, FR-016c): effective settings with where the host is defined, the
//! `Match` note, the host-key policy explanation, and the authoritative `ssh -G` output on
//! demand (research R2: never run for every host at start-up).

use std::io::Read as _;
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use rooty_inventory::Host;
use rooty_ssh::command::SshCommand;
use rooty_sshconfig::HostKeyPolicy;

use crate::overview::display_path;

/// `ssh -G` normally answers at once, but `Match exec` can run user commands.
pub const SSH_G_TIMEOUT: Duration = Duration::from_secs(10);

/// One labelled value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Fluent id of the label.
    pub label_id: &'static str,
    /// The value as shown.
    pub value: String,
}

/// The effective settings Rooty shows, in display order; unset optional values are left out.
#[must_use]
pub fn rows(host: &Host, os_user: &str) -> Vec<Row> {
    let e = &host.effective;
    let mut out = vec![
        Row {
            label_id: "details-hostname",
            value: e.hostname.clone(),
        },
        Row {
            label_id: "details-user",
            value: e.user.clone().unwrap_or_else(|| os_user.to_owned()),
        },
        Row {
            label_id: "details-port",
            value: e.port.to_string(),
        },
    ];
    let mut push = |label_id, value: String| {
        if !value.is_empty() {
            out.push(Row { label_id, value });
        }
    };
    push("details-aliases", host.aliases.join(", "));
    push("details-proxy-jump", e.proxy_jump.join(", "));
    push("details-identity-files", e.identity_files.join(", "));
    push(
        "details-strict-host-key-checking",
        e.strict_host_key_checking.clone().unwrap_or_default(),
    );
    push(
        "details-user-known-hosts-file",
        e.user_known_hosts_files.join(" "),
    );
    push(
        "details-known-hosts-command",
        e.known_hosts_command.clone().unwrap_or_default(),
    );
    push(
        "details-server-alive-interval",
        e.server_alive_interval
            .map_or_else(String::new, |s| s.to_string()),
    );
    push(
        "details-tags",
        host.tags
            .iter()
            .map(|t| t.name.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    );
    if e.proxy_command {
        out.push(Row {
            label_id: "details-proxy-command",
            value: String::new(),
        });
    }
    out
}

/// "~/.ssh/config:8" — the file and line of the `Host` line.
#[must_use]
pub fn source_text(host: &Host, home: &Path) -> String {
    format!(
        "{}:{}",
        display_path(&host.source.path, home),
        host.source.lines.start()
    )
}

/// Fluent id of the explanation shown with a relaxed host-key policy (FR-016c).
#[must_use]
pub fn policy_explanation_id(policy: HostKeyPolicy) -> Option<&'static str> {
    match policy {
        HostKeyPolicy::Strict => None,
        HostKeyPolicy::AcceptNew => Some("host-key-accept-new-explain"),
        HostKeyPolicy::Off => Some("host-key-off-explain"),
    }
}

/// State of the on-demand `ssh -G` check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SshG {
    /// Not asked for yet.
    NotRun,
    /// Running.
    Running,
    /// `ssh -G` output as (keyword, value) pairs, in its order.
    Done(Vec<(String, String)>),
    /// Why it failed, for display.
    Failed(SshGError),
}

/// Why `ssh -G` gave no settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SshGError {
    /// `ssh` could not be started.
    NotStarted(String),
    /// It ran longer than [`SSH_G_TIMEOUT`] and was stopped.
    TimedOut,
    /// It exited with an error: its first message line, or the exit code.
    Failed {
        /// Exit code, if any.
        code: Option<i32>,
        /// First non-empty stderr line.
        message: String,
    },
}

impl SshGError {
    /// Fluent id and arguments for the message.
    #[must_use]
    pub fn message(&self) -> (&'static str, Vec<(&'static str, String)>) {
        match self {
            Self::NotStarted(reason) => ("ssh-g-not-started", vec![("reason", reason.clone())]),
            Self::TimedOut => (
                "ssh-g-timed-out",
                vec![("seconds", SSH_G_TIMEOUT.as_secs().to_string())],
            ),
            Self::Failed { message, .. } if !message.is_empty() => {
                ("ssh-g-failed", vec![("message", message.clone())])
            }
            Self::Failed { code, .. } => (
                "ssh-g-failed-code",
                vec![("code", code.map_or_else(|| "?".into(), |c| c.to_string()))],
            ),
        }
    }
}

/// Parses `ssh -G` output: one "keyword value" per line.
#[must_use]
pub fn parse_ssh_g(stdout: &str) -> Vec<(String, String)> {
    stdout
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let (k, v) = l.split_once(' ').unwrap_or((l, ""));
            (!k.is_empty()).then(|| (k.to_owned(), v.trim().to_owned()))
        })
        .collect()
}

/// Runs `ssh -G` (blocking; call from a background task).
#[must_use]
pub fn run_ssh_g(command: &SshCommand, timeout: Duration) -> SshG {
    let mut child = match command
        .to_command()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => return SshG::Failed(SshGError::NotStarted(e.to_string())),
    };
    // Read output on threads so a full pipe cannot block the child.
    let mut out = child.stdout.take().map(|mut s| {
        std::thread::spawn(move || {
            let mut b = String::new();
            let _ = s.read_to_string(&mut b);
            b
        })
    });
    let mut err = child.stderr.take().map(|mut s| {
        std::thread::spawn(move || {
            let mut b = String::new();
            let _ = s.read_to_string(&mut b);
            b
        })
    });
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return SshG::Failed(SshGError::TimedOut);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return SshG::Failed(SshGError::NotStarted(e.to_string())),
        }
    };
    let join = |h: &mut Option<std::thread::JoinHandle<String>>| {
        h.take().and_then(|h| h.join().ok()).unwrap_or_default()
    };
    let (stdout, stderr) = (join(&mut out), join(&mut err));
    if status.success() {
        SshG::Done(parse_ssh_g(&stdout))
    } else {
        let message = stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or_default()
            .to_owned();
        SshG::Failed(SshGError::Failed {
            code: status.code(),
            message,
        })
    }
}
