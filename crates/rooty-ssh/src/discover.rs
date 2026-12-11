//! Finding the installed OpenSSH client and checking its version (FR-015a). Rooty needs 8.4
//! or newer (`SSH_ASKPASS_REQUIRE`). The check runs at start, when the custom-path setting
//! changes, and when the window regains focus while no suitable client was found.

use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::command::{Sandbox, SshCommand};

/// Oldest supported OpenSSH.
pub const MIN_VERSION: (u32, u32) = (8, 4);

/// What the check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Discovery {
    /// A suitable client.
    Ready {
        /// The `ssh` to run (in Flatpak: the name run on the host).
        program: PathBuf,
        /// (major, minor).
        version: (u32, u32),
    },
    /// No `ssh` at the custom path or on `PATH`.
    NotFound,
    /// Found, but older than [`MIN_VERSION`].
    TooOld {
        /// The `ssh` found.
        program: PathBuf,
        /// Its version.
        version: (u32, u32),
    },
    /// Found, but `ssh -V` did not report an OpenSSH version.
    Unrecognized {
        /// The `ssh` found.
        program: PathBuf,
        /// First line it printed.
        output: String,
    },
}

impl Discovery {
    /// Whether connect and metrics are available.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready { .. })
    }

    /// Fluent id of the banner shown when not ready.
    #[must_use]
    pub fn banner_id(&self) -> Option<&'static str> {
        match self {
            Self::Ready { .. } => None,
            Self::NotFound => Some("ssh-missing"),
            Self::TooOld { .. } => Some("ssh-too-old"),
            Self::Unrecognized { .. } => Some("ssh-unrecognized"),
        }
    }
}

/// Parses `ssh -V` output: `OpenSSH_9.6p1 Ubuntu-3, OpenSSL 3.0.13` or
/// `OpenSSH_for_Windows_8.6p1, LibreSSL 3.4.3`.
#[must_use]
pub fn parse_version(output: &str) -> Option<(u32, u32)> {
    let start = output.find("OpenSSH_")? + "OpenSSH_".len();
    let rest = output[start..].trim_start_matches("for_Windows_");
    let digits: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = digits.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    Some((major, minor))
}

/// Looks for `name` in the folders of `path_var` (with `PATHEXT` extensions on Windows).
#[must_use]
pub fn find_on_path(name: &str, path_var: &std::ffi::OsStr) -> Option<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        Vec::new()
    };
    std::env::split_paths(path_var)
        .filter(|d| d.is_absolute())
        .find_map(|dir| {
            let plain = dir.join(name);
            if is_executable(&plain) {
                return Some(plain);
            }
            exts.iter()
                .map(|e| dir.join(format!("{name}{e}")))
                .find(|p| is_executable(p))
        })
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && has_exec_bit(&meta))
}

#[cfg(unix)]
fn has_exec_bit(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn has_exec_bit(_: &std::fs::Metadata) -> bool {
    true
}

/// Classifies the output of `ssh -V` run as `program`.
#[must_use]
pub fn classify(program: PathBuf, output: &str) -> Discovery {
    match parse_version(output) {
        Some(version) if version >= MIN_VERSION => Discovery::Ready { program, version },
        Some(version) => Discovery::TooOld { program, version },
        None => Discovery::Unrecognized {
            program,
            output: output
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or_default()
                .to_owned(),
        },
    }
}

/// Finds and checks `ssh`: the custom path if set, otherwise `PATH` (in Flatpak, the host's
/// `ssh`). Blocking; run it off the UI thread.
#[must_use]
pub fn discover(custom: Option<&Path>, sandbox: &Sandbox) -> Discovery {
    let program = match (custom, sandbox) {
        (Some(p), _) => p.to_owned(),
        (None, Sandbox::Flatpak) => PathBuf::from("ssh"),
        (None, Sandbox::None) => {
            match std::env::var_os("PATH").and_then(|p| find_on_path("ssh", &p)) {
                Some(p) => p,
                None => return Discovery::NotFound,
            }
        }
    };
    let out = SshCommand::new(sandbox.clone())
        .program(&program)
        .version()
        .to_command()
        .stdin(Stdio::null())
        .output();
    match out {
        // `ssh -V` prints to stderr; some builds use stdout.
        Ok(o) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stderr),
                String::from_utf8_lossy(&o.stdout)
            );
            classify(program, &text)
        }
        Err(_) => Discovery::NotFound,
    }
}
