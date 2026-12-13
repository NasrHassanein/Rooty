//! Opt-in crash reports (FR-030, FR-031; research R14). Nothing is collected unless the user
//! chose "on"; a report holds only the fields of [`Report`], redacted of the user's name, home
//! folder, host names and addresses. Reports wait in `crash-reports/` of the state folder until
//! they are sent, so Reset (FR-036) can delete the unsent ones.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rooty_settings::settings::CrashReports;

/// Folder of unsent reports, inside the state folder.
pub const PENDING_DIR: &str = "crash-reports";
/// At most this many unsent reports are kept; the oldest go first.
pub const MAX_PENDING: usize = 5;
/// Frames beyond this many are dropped.
pub const MAX_FRAMES: usize = 64;
/// A frame longer than this is replaced, however harmless it looks.
pub const MAX_FRAME_LEN: usize = 200;
/// What a frame becomes when it is not on the allow-list.
pub const DROPPED_FRAME: &str = "<dropped>";

/// Allow-list for a stack frame: Rust path syntax only, meaning letters, digits, spaces and
/// the punctuation `_:<>{}()&,[]#'$.*`. Slashes, backslashes, `@`, `=`, double quotes and
/// everything else are not on it, so a path, an address with a user, or a value can never
/// ride along in a frame.
#[must_use]
pub fn frame_allowed(frame: &str) -> bool {
    !frame.is_empty()
        && frame.len() <= MAX_FRAME_LEN
        && frame
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _:<>{}()&,[]#'$.*".contains(c))
}

/// Allow-list for a version: digits, letters, `.`, `-`, `+`.
fn version_allowed(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 40
        && v.chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))
}

/// Whether crash data may be collected at all: only after an explicit "on".
#[must_use]
pub fn may_collect(choice: CrashReports) -> bool {
    choice == CrashReports::On
}

/// What identifies the user and must never leave the machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Redactions {
    /// The home folder.
    pub home: PathBuf,
    /// The OS user name.
    pub user: String,
    /// Host aliases and names from the SSH config.
    pub hosts: Vec<String>,
}

fn is_ipv4_char(c: char) -> bool {
    c.is_ascii_digit() || c == '.'
}

/// Replaces the home folder, user name, host names and IPv4 addresses in `text`.
#[must_use]
pub fn redact(text: &str, r: &Redactions) -> String {
    let mut out = text.to_owned();
    let home = r.home.to_string_lossy();
    if home.len() > 1 {
        out = out.replace(home.as_ref(), "~");
    }
    // Longest first, so `db.example.com` goes before `db`.
    let mut names: Vec<&str> = r
        .hosts
        .iter()
        .map(String::as_str)
        .chain((!r.user.is_empty()).then_some(r.user.as_str()))
        .filter(|n| n.len() >= 2)
        .collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for name in names {
        let label = if name == r.user { "<user>" } else { "<host>" };
        out = out.replace(name, label);
    }
    // IPv4 addresses: four dot-separated numbers.
    let mut result = String::with_capacity(out.len());
    let mut run = String::new();
    let flush = |run: &mut String, result: &mut String| {
        let parts: Vec<&str> = run.split('.').collect();
        let is_ip = parts.len() == 4
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u16>().is_ok_and(|n| n <= 255));
        result.push_str(if is_ip { "<address>" } else { run });
        run.clear();
    };
    for c in out.chars() {
        if is_ipv4_char(c) {
            run.push(c);
        } else {
            flush(&mut run, &mut result);
            result.push(c);
        }
    }
    flush(&mut run, &mut result);
    result
}

/// The only data a report carries (FR-031).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Rooty's version.
    pub app_version: String,
    /// Operating system.
    pub os: String,
    /// CPU architecture.
    pub arch: String,
    /// Where it panicked, as `crates/…/file.rs:line`; never an absolute path.
    pub location: Option<String>,
    /// Function names of the stack, innermost first. No arguments, values or file paths.
    pub frames: Vec<String>,
}

/// `crates/…` part of a source path, so no build-machine folder is reported.
fn relative_source(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let start = path.find("crates/")?;
    let rel = &path[start..];
    rel.chars()
        .all(|c| c.is_ascii_alphanumeric() || "_-./".contains(c))
        .then(|| rel.to_owned())
}

/// Function names from `std::backtrace::Backtrace` text (`   3: name`, then `at file:line`).
fn frames_of(backtrace: &str) -> Vec<String> {
    backtrace
        .lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (n, name) = l.split_once(':')?;
            n.chars().all(|c| c.is_ascii_digit()).then_some(())?;
            let name = name.trim();
            (!name.is_empty()).then(|| name.to_owned())
        })
        .take(MAX_FRAMES)
        .collect()
}

impl Report {
    /// Builds a report from what a panic hook sees, redacted.
    #[must_use]
    pub fn from_panic(
        version: &str,
        location: Option<(&str, u32)>,
        backtrace: &str,
        r: &Redactions,
    ) -> Self {
        Self {
            app_version: if version_allowed(version) {
                version.to_owned()
            } else {
                "unknown".to_owned()
            },
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            location: location.and_then(|(f, l)| relative_source(f).map(|f| format!("{f}:{l}"))),
            frames: frames_of(backtrace)
                .into_iter()
                .map(|f| redact(&f, r))
                .map(|f| {
                    if frame_allowed(&f) {
                        f
                    } else {
                        DROPPED_FRAME.to_owned()
                    }
                })
                .collect(),
        }
    }

    /// The JSON that would be sent: exactly these keys and no others.
    #[must_use]
    pub fn to_json(&self) -> String {
        serde_json::json!({
            "app_version": self.app_version,
            "os": self.os,
            "arch": self.arch,
            "location": self.location,
            "frames": self.frames,
        })
        .to_string()
    }
}

/// Unsent reports, oldest first.
#[must_use]
pub fn pending(state: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(state.join(PENDING_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    files
}

/// Keeps `report` for sending, but only when the user opted in; returns where it went.
///
/// # Errors
/// The file could not be written.
pub fn store_pending(
    state: &Path,
    choice: CrashReports,
    report: &Report,
    unix_secs: u64,
) -> io::Result<Option<PathBuf>> {
    if !may_collect(choice) {
        return Ok(None);
    }
    let dir = state.join(PENDING_DIR);
    std::fs::create_dir_all(&dir)?;
    let mut n = 0;
    let path = loop {
        let p = dir.join(format!("crash-{unix_secs:012}-{n}.json"));
        if !p.exists() {
            break p;
        }
        n += 1;
    };
    std::fs::write(&path, report.to_json())?;
    let files = pending(state);
    for old in files.iter().take(files.len().saturating_sub(MAX_PENDING)) {
        let _ = std::fs::remove_file(old);
    }
    Ok(Some(path))
}

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Turns collection on or off while running (the settings change takes effect at once).
pub fn set_enabled(choice: CrashReports) {
    ENABLED.store(may_collect(choice), Ordering::Relaxed);
}

/// Installs the panic hook. It keeps a report only while collection is on, then runs the
/// previous hook.
pub fn install_hook(state: PathBuf, version: &'static str, redactions: Redactions) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if ENABLED.load(Ordering::Relaxed) {
            let location = info.location().map(|l| (l.file(), l.line()));
            let trace = std::backtrace::Backtrace::force_capture().to_string();
            let report = Report::from_panic(version, location, &trace, &redactions);
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let _ = store_pending(&state, CrashReports::On, &report, now);
        }
        previous(info);
    }));
}
