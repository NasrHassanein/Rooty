//! Host-key decisions (FR-016, FR-016a, FR-016b, FR-016c). OpenSSH does the checking and,
//! when the user accepts an unknown key at its terminal prompt, appends it honouring
//! `HashKnownHosts`; Rooty never writes or removes known-hosts entries (research R1). This
//! module reads what `ssh` reported: why a connection or probe failed, and for a changed key
//! the details the warning shows (old and new fingerprints, the offending entry, the exact
//! removal command).

use std::path::{Path, PathBuf};

/// Why `ssh` did not connect, from its error output (also the history failure category).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diagnosis {
    /// The host key differs from the recorded one (FR-016b).
    HostKeyChanged(ChangedKey),
    /// The key is unknown and was not accepted: declined at the prompt, or a probe in batch
    /// mode ("host key not trusted", FR-016a).
    HostKeyNotTrusted,
    /// Authentication rejected.
    AuthRejected,
    /// Name resolution, refused, timed out, no route, or a failing jump hop.
    Unreachable,
    /// Anything else; the first error line is kept for display.
    Other(String),
}

/// What is known about a changed host key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChangedKey {
    /// Key type, e.g. `ED25519`.
    pub key_type: Option<String>,
    /// Fingerprint of the key the server sent now.
    pub new_fingerprint: Option<String>,
    /// The known-hosts file and line holding the old key.
    pub offending: Option<(PathBuf, u32)>,
    /// The removal command `ssh` printed, if any.
    pub remove_command: Option<String>,
}

const CHANGED_MARK: &str = "REMOTE HOST IDENTIFICATION HAS CHANGED";

const UNREACHABLE: &[&str] = &[
    "Could not resolve hostname",
    "Connection refused",
    "Connection timed out",
    "Operation timed out",
    "No route to host",
    "Network is unreachable",
    "kex_exchange_identification",
    "Connection closed by UNKNOWN",
    "Connection reset by peer",
    "channel 0: open failed",
    "stdio forwarding failed",
    "Temporary failure in name resolution",
];

/// Reads `ssh`'s error output after a failed connection or probe.
#[must_use]
pub fn diagnose(stderr: &str) -> Diagnosis {
    if stderr.contains(CHANGED_MARK) {
        return Diagnosis::HostKeyChanged(parse_changed(stderr));
    }
    if stderr.contains("Host key verification failed") {
        return Diagnosis::HostKeyNotTrusted;
    }
    if stderr.contains("Permission denied") || stderr.contains("Too many authentication failures") {
        return Diagnosis::AuthRejected;
    }
    if UNREACHABLE.iter().any(|m| stderr.contains(m)) {
        return Diagnosis::Unreachable;
    }
    Diagnosis::Other(
        stderr
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or_default()
            .to_owned(),
    )
}

/// Which hop of a connection could not be reached (spec edge case: a jump chain reports
/// which hop failed).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailedHop {
    /// A TCP connection to this host and port failed (the first hop, or a jump host).
    Connect {
        /// Host as `ssh` printed it.
        host: String,
        /// Port.
        port: u16,
        /// Why (`Connection refused`, …).
        reason: String,
    },
    /// This name could not be resolved.
    Resolve {
        /// The name.
        host: String,
    },
    /// The jump host was reached but could not reach the next hop.
    Forward {
        /// What the jump host reported.
        reason: String,
    },
}

/// Finds the failing hop in `ssh`'s error output.
#[must_use]
pub fn failed_hop(stderr: &str) -> Option<FailedHop> {
    for line in stderr.lines().map(str::trim) {
        // "ssh: connect to host 127.0.0.1 port 2299: Connection refused"
        if let Some(rest) = line.split_once("connect to host ").map(|(_, r)| r)
            && let Some((host, rest)) = rest.split_once(" port ")
            && let Some((port, reason)) = rest.split_once(": ")
            && let Ok(port) = port.parse()
        {
            return Some(FailedHop::Connect {
                host: host.to_owned(),
                port,
                reason: reason.to_owned(),
            });
        }
        // "ssh: Could not resolve hostname nowhere: Name or service not known"
        if let Some(rest) = line
            .split_once("Could not resolve hostname ")
            .map(|(_, r)| r)
        {
            let host = rest.split_once(':').map_or(rest, |(h, _)| h);
            return Some(FailedHop::Resolve {
                host: host.to_owned(),
            });
        }
        // "channel 0: open failed: connect failed: Name does not resolve"
        if let Some(reason) = line.strip_prefix("channel 0: open failed: ") {
            return Some(FailedHop::Forward {
                reason: reason.to_owned(),
            });
        }
    }
    None
}

/// Parses the "REMOTE HOST IDENTIFICATION HAS CHANGED" report.
#[must_use]
pub fn parse_changed(stderr: &str) -> ChangedKey {
    let mut out = ChangedKey::default();
    let lines: Vec<&str> = stderr.lines().map(str::trim).collect();
    for (i, line) in lines.iter().enumerate() {
        // "The fingerprint for the ED25519 key sent by the remote host is" + next line.
        if let Some(rest) = line.strip_prefix("The fingerprint for the ") {
            out.key_type = rest.split_whitespace().next().map(str::to_owned);
            out.new_fingerprint = lines
                .get(i + 1)
                .map(|l| l.trim_end_matches('.').to_owned())
                .filter(|f| f.contains(':'));
        }
        // "Offending ED25519 key in /home/u/.ssh/known_hosts:3"
        if let Some(location) = line
            .strip_prefix("Offending ")
            .and_then(|r| r.split_once(" key in "))
            .map(|(_, l)| l)
            && let Some((file, n)) = location.rsplit_once(':')
            && let Ok(n) = n.trim().parse()
        {
            out.offending = Some((PathBuf::from(file), n));
        }
        if line.starts_with("ssh-keygen ") && line.contains(" -R ") {
            out.remove_command = Some((*line).to_owned());
        }
    }
    out
}

/// The known-hosts name for a host: `host`, or `[host]:port` for a port other than 22.
#[must_use]
pub fn known_hosts_name(hostname: &str, port: u16) -> String {
    if port == 22 {
        hostname.to_owned()
    } else {
        format!("[{hostname}]:{port}")
    }
}

fn quote(s: &str) -> String {
    if cfg!(windows) {
        format!("\"{s}\"")
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// The exact command that removes the old key (FR-016b): the one `ssh` printed if any,
/// otherwise built from the host and the offending file.
#[must_use]
pub fn removal_command(changed: &ChangedKey, hostname: &str, port: u16) -> String {
    if let Some(c) = &changed.remove_command {
        return c.clone();
    }
    let name = quote(&known_hosts_name(hostname, port));
    match &changed.offending {
        Some((file, _)) => format!(
            "ssh-keygen -f {} -R {name}",
            quote(&file.display().to_string())
        ),
        None => format!("ssh-keygen -R {name}"),
    }
}

/// Arguments for `ssh-keygen` that print the recorded fingerprint (the "old" one).
#[must_use]
pub fn old_fingerprint_args(hostname: &str, port: u16, file: &Path) -> Vec<std::ffi::OsString> {
    vec![
        "-l".into(),
        "-F".into(),
        known_hosts_name(hostname, port).into(),
        "-f".into(),
        file.as_os_str().to_owned(),
    ]
}

/// Parses `ssh-keygen -l -F` output: `(key type, fingerprint)` of each recorded key.
#[must_use]
pub fn parse_fingerprints(output: &str) -> Vec<(String, String)> {
    output
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let (_, kind, fp) = (words.next()?, words.next()?, words.next()?);
            (fp.starts_with("SHA256:") || fp.starts_with("MD5:"))
                .then(|| (kind.to_owned(), fp.to_owned()))
        })
        .collect()
}

/// A host's key state as probes see it (FR-016a, FR-016b).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum KeyState {
    /// Nothing wrong known.
    #[default]
    Trusted,
    /// Unknown key: "host key not trusted" until the user connects and accepts.
    NotTrusted,
    /// Changed key: probes pause until the known-hosts file changes or "check again".
    Changed(ChangedKey),
}

impl KeyState {
    /// After a probe or connection (`None` = it worked). Failures that say nothing about the
    /// key (unreachable, authentication) leave the state as it was.
    pub fn update(&mut self, diagnosis: Option<&Diagnosis>) {
        match diagnosis {
            None => *self = Self::Trusted,
            Some(Diagnosis::HostKeyChanged(c)) => *self = Self::Changed(c.clone()),
            Some(Diagnosis::HostKeyNotTrusted) => *self = Self::NotTrusted,
            Some(_) => {}
        }
    }

    /// Whether probes for the host are paused (no retries).
    #[must_use]
    pub fn probes_paused(&self) -> bool {
        matches!(self, Self::Changed(_))
    }

    /// The known-hosts file changed or the user chose "check again": probing resumes.
    pub fn check_again(&mut self) {
        if self.probes_paused() {
            *self = Self::Trusted;
        }
    }

    /// Fluent id of the card/row marker, if any.
    #[must_use]
    pub fn marker_id(&self) -> Option<&'static str> {
        match self {
            Self::Trusted => None,
            Self::NotTrusted => Some("host-key-not-trusted"),
            Self::Changed(_) => Some("host-key-changed"),
        }
    }
}
