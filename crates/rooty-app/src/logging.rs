//! The local log (FR-029, FR-030; research R14, R34).
//!
//! - Files `rooty.log`, `rooty.log.1` … `rooty.log.4` in the log folder: rotated at 2 MB, at
//!   most 5 files, oldest deleted first.
//! - Files older than 14 days are deleted at start and daily; future-dated files are kept.
//! - Debug level lasts 24 hours of running time. At start it reverts if the saved end time is
//!   past or more than 24 hours ahead (clock changes cannot extend it).
//! - Fields whose names suggest secrets are dropped, and events from terminal I/O and
//!   connection-history targets are never written.

use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use file_rotate::compression::Compression;
use file_rotate::suffix::AppendCount;
use file_rotate::{ContentLimit, FileRotate};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Metadata, Subscriber};
use tracing_subscriber::Layer;
use tracing_subscriber::layer::Context;

/// Name of the current log file.
pub const LOG_FILE: &str = "rooty.log";
/// Rotate when the current file reaches this size.
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
/// Files kept, including the current one.
pub const MAX_FILES: usize = 5;
/// Log files older than this are deleted.
pub const MAX_AGE: Duration = Duration::from_hours(14 * 24);
/// How long debug level lasts.
pub const DEBUG_DURATION: Duration = Duration::from_hours(24);

/// Field names containing any of these are dropped (FR-030).
pub const SENSITIVE_FIELDS: &[&str] = &[
    "password",
    "passphrase",
    "secret",
    "token",
    "private_key",
    "credential",
];

/// Events from these targets (and their children) are never written: terminal input and
/// output, and connection history (FR-030, FR-017i).
pub const NEVER_LOGGED_TARGETS: &[&str] = &["rooty::pty", "rooty_terminal::io", "rooty::history"];

/// A writer that rotates `rooty.log` in `dir` at [`MAX_FILE_BYTES`], keeping [`MAX_FILES`].
#[must_use]
pub fn rotating_writer(dir: &Path) -> FileRotate<AppendCount> {
    FileRotate::new(
        dir.join(LOG_FILE),
        AppendCount::new(MAX_FILES - 1),
        ContentLimit::Bytes(MAX_FILE_BYTES),
        Compression::None,
        None,
    )
}

/// Deletes log files in `dir` last modified more than [`MAX_AGE`] before `now`. Files dated
/// in the future are kept (research R34). Returns the deleted paths.
///
/// # Errors
/// The folder cannot be listed. Files that cannot be deleted are skipped.
pub fn prune_old_logs(dir: &Path, now: SystemTime) -> std::io::Result<Vec<PathBuf>> {
    let mut deleted = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let is_log = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(LOG_FILE));
        let Ok(modified) = entry.metadata().and_then(|m| m.modified()) else {
            continue;
        };
        let too_old = now.duration_since(modified).is_ok_and(|age| age > MAX_AGE);
        if is_log && too_old && std::fs::remove_file(entry.path()).is_ok() {
            deleted.push(entry.path());
        }
    }
    Ok(deleted)
}

/// The level to start with, from the saved settings (FR-029, research R34).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartLevel {
    /// Normal level; if debug was saved, the caller clears `debug_until`.
    Info,
    /// Debug for the remaining time, counted on the monotonic clock from now.
    Debug {
        /// Time left.
        remaining: Duration,
    },
}

/// Applies the start-up rule: debug continues only if `debug_until` is in the future and at
/// most [`DEBUG_DURATION`] ahead of `now`.
#[must_use]
pub fn start_level(debug: bool, debug_until: Option<SystemTime>, now: SystemTime) -> StartLevel {
    match (
        debug,
        debug_until.and_then(|until| until.duration_since(now).ok()),
    ) {
        (true, Some(remaining)) if !remaining.is_zero() && remaining <= DEBUG_DURATION => {
            StartLevel::Debug { remaining }
        }
        _ => StartLevel::Info,
    }
}

/// Counts down debug level on the monotonic clock while Rooty runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebugTimer {
    ends: Instant,
}

impl DebugTimer {
    /// Debug enabled now by the user: lasts [`DEBUG_DURATION`].
    #[must_use]
    pub fn enabled_now(now: Instant) -> Self {
        Self {
            ends: now + DEBUG_DURATION,
        }
    }

    /// Debug continued at start with `remaining` time.
    #[must_use]
    pub fn resumed(now: Instant, remaining: Duration) -> Self {
        Self {
            ends: now + remaining.min(DEBUG_DURATION),
        }
    }

    /// Whether debug level must revert now.
    #[must_use]
    pub fn expired(&self, now: Instant) -> bool {
        now >= self.ends
    }
}

/// Shared switch between info and debug level.
#[derive(Debug, Clone, Default)]
pub struct LevelSwitch(Arc<AtomicBool>);

impl LevelSwitch {
    /// Turns debug level on or off.
    pub fn set_debug(&self, on: bool) {
        self.0.store(on, Ordering::Relaxed);
    }

    /// Whether debug level is on.
    #[must_use]
    pub fn is_debug(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// A `tracing` layer that writes one redacted line per event.
pub struct LogLayer {
    sink: Mutex<Box<dyn Write + Send>>,
    level: LevelSwitch,
}

impl LogLayer {
    /// Writes to `sink` at the level chosen by `level`.
    #[must_use]
    pub fn new(sink: Box<dyn Write + Send>, level: LevelSwitch) -> Self {
        Self {
            sink: Mutex::new(sink),
            level,
        }
    }
}

fn never_logged(target: &str) -> bool {
    NEVER_LOGGED_TARGETS.iter().any(|t| {
        target == *t
            || target
                .strip_prefix(t)
                .is_some_and(|rest| rest.starts_with("::"))
    })
}

fn sensitive(field: &str) -> bool {
    let field = field.to_ascii_lowercase();
    SENSITIVE_FIELDS.iter().any(|s| field.contains(s))
}

impl<S: Subscriber> Layer<S> for LogLayer {
    fn enabled(&self, meta: &Metadata<'_>, _ctx: Context<'_, S>) -> bool {
        let max = if self.level.is_debug() {
            Level::DEBUG
        } else {
            Level::INFO
        };
        *meta.level() <= max && !never_logged(meta.target())
    }

    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let meta = event.metadata();
        if never_logged(meta.target()) {
            return;
        }
        let mut line = Line::default();
        event.record(&mut line);
        let text = format!(
            "{} {:<5} {}: {}{}\n",
            rooty_fsutil::time::rfc3339(SystemTime::now()),
            meta.level(),
            meta.target(),
            line.message,
            line.fields
        );
        if let Ok(mut sink) = self.sink.lock() {
            // A failing log write must never disturb the app.
            let _ = sink.write_all(text.as_bytes());
            let _ = sink.flush();
        }
    }
}

#[derive(Default)]
struct Line {
    message: String,
    fields: String,
}

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.message, "{value:?}");
        } else if !sensitive(field.name()) {
            let _ = write!(self.fields, " {}={value:?}", field.name());
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else if !sensitive(field.name()) {
            let _ = write!(self.fields, " {}={value:?}", field.name());
        }
    }
}
