//! Saves Rooty-owned files and owns the "Could not save a Rooty file" notice (FR-035;
//! research R31).
//!
//! After a change, and every [`RETRY_INTERVAL`] while something is unsaved, the monitor
//! flushes every dirty store. If any save fails it raises one notice listing each file and
//! reason; once all stores are saved it clears the notice.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use rooty_settings::{SaveError, Store};

use crate::notices::{NoticeContent, NoticeKind, NoticeRegistry};

/// How often failed saves are retried without a new change.
pub const RETRY_INTERVAL: Duration = Duration::from_mins(5);

/// Fluent message id of the notice.
pub const MESSAGE: &str = "notice-could-not-save";

/// Something that can be saved: a [`Store`] or a test double.
pub trait Saveable {
    /// Whether there are unsaved changes.
    fn is_dirty(&self) -> bool;
    /// Saves if dirty, keeping the in-memory state on failure.
    ///
    /// # Errors
    /// The failed save.
    fn flush(&mut self) -> Result<(), SaveError>;
}

impl Saveable for Store {
    fn is_dirty(&self) -> bool {
        Store::is_dirty(self)
    }
    fn flush(&mut self) -> Result<(), SaveError> {
        Store::flush(self)
    }
}

/// Tracks failed saves and when to retry them.
#[derive(Debug, Default)]
pub struct SaveMonitor {
    failures: Vec<(PathBuf, String)>,
    last_attempt: Option<Instant>,
}

impl SaveMonitor {
    /// A monitor with nothing failing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Files that failed in the last attempt, with reasons.
    #[must_use]
    pub fn failures(&self) -> &[(PathBuf, String)] {
        &self.failures
    }

    /// Call after any change to a store: saves every dirty store now.
    pub fn on_change(
        &mut self,
        stores: &mut [&mut dyn Saveable],
        notices: &mut NoticeRegistry,
        now: Instant,
        wall: SystemTime,
    ) {
        self.save_all(stores, notices, now, wall);
    }

    /// Call periodically (for example every minute): retries when saves are failing and
    /// [`RETRY_INTERVAL`] has passed since the last attempt.
    pub fn tick(
        &mut self,
        stores: &mut [&mut dyn Saveable],
        notices: &mut NoticeRegistry,
        now: Instant,
        wall: SystemTime,
    ) {
        let due = self
            .last_attempt
            .is_none_or(|t| now.duration_since(t) >= RETRY_INTERVAL);
        if !self.failures.is_empty() && due {
            self.save_all(stores, notices, now, wall);
        }
    }

    fn save_all(
        &mut self,
        stores: &mut [&mut dyn Saveable],
        notices: &mut NoticeRegistry,
        now: Instant,
        wall: SystemTime,
    ) {
        self.last_attempt = Some(now);
        self.failures.clear();
        for store in stores.iter_mut().filter(|s| s.is_dirty()) {
            if let Err(e) = store.flush() {
                self.failures.push((e.path.clone(), e.source.to_string()));
            }
        }
        if self.failures.is_empty() {
            notices.clear(NoticeKind::CouldNotSave);
        } else {
            let files: Vec<String> = self
                .failures
                .iter()
                .map(|(p, why)| format!("{}: {why}", p.display()))
                .collect();
            let content = NoticeContent::new(MESSAGE)
                .arg("count", self.failures.len().to_string())
                .arg("files", files.join("\n"));
            notices.raise(NoticeKind::CouldNotSave, content, wall);
        }
    }
}
