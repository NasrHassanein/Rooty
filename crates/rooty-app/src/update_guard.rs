//! Start-failure detection and rollback (FR-028a; research R30). Before any UI the guard counts
//! a start; reaching the success point (main window shown, settings loaded) resets the
//! count; a user quit during start-up takes the count back; a start that does not succeed
//! within [`WATCHDOG`] stays counted. When the count has reached 2 the previous version is
//! restored and the version that failed is skipped from then on.

use std::io;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use rooty_settings::{Store, VersionedFile};

use crate::updater::{STATE_FILE, STATE_SCHEMA, UpdaterState};

/// How long a start may take before it counts as failed.
pub const WATCHDOG: Duration = Duration::from_secs(60);
/// Failed starts in a row that trigger the rollback.
pub const MAX_FAILED_STARTS: u8 = 2;

/// What the guard decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// Start this version.
    Launch,
    /// Put this version back and start it instead; the failing one is now skipped.
    Rollback {
        /// The version to restore.
        restore: String,
        /// The version that failed twice.
        skipped: String,
    },
}

fn roll_back(state: &mut UpdaterState, current: &str) -> Start {
    let Some(previous) = state.previous_version.take() else {
        // Nothing to go back to (not an update): never block starting.
        state.failed_starts = 0;
        return Start::Launch;
    };
    if !state.skipped_versions.iter().any(|v| v == current) {
        state.skipped_versions.push(current.to_owned());
    }
    state.staged_version = None;
    state.failed_starts = 0;
    Start::Rollback {
        restore: previous,
        skipped: current.to_owned(),
    }
}

/// Called before any UI. `current` is the version about to start. Only the first starts of a
/// newly applied version are counted (there is a `previous_version` to go back to).
pub fn begin(state: &mut UpdaterState, current: &str) -> Start {
    if state.previous_version.is_none() {
        state.failed_starts = 0;
        return Start::Launch;
    }
    if state.failed_starts >= MAX_FAILED_STARTS {
        return roll_back(state, current);
    }
    state.failed_starts += 1;
    Start::Launch
}

/// The main window is shown and settings are loaded: the new version is good, and the old
/// one can be deleted. Returns the version whose files are no longer needed.
pub fn succeeded(state: &mut UpdaterState) -> Option<String> {
    state.failed_starts = 0;
    state.staged_version = None;
    state.previous_version.take()
}

/// The user quit while Rooty was starting: that is not a failure.
pub fn user_quit_during_start(state: &mut UpdaterState) {
    state.failed_starts = state.failed_starts.saturating_sub(1);
}

/// The 60-second timer ran out before [`succeeded`]. The attempt stays counted; when that
/// makes the second failure, roll back now (the hung process exits and the old version starts).
pub fn watchdog_fired(state: &mut UpdaterState, current: &str) -> Option<Start> {
    (state.previous_version.is_some() && state.failed_starts >= MAX_FAILED_STARTS)
        .then(|| roll_back(state, current))
}

/// Measures the start-up time.
#[derive(Debug, Clone, Copy)]
pub struct Watchdog {
    started: Instant,
    armed: bool,
}

impl Watchdog {
    /// Starts timing.
    #[must_use]
    pub fn new(now: Instant) -> Self {
        Self {
            started: now,
            armed: true,
        }
    }

    /// The start succeeded: nothing more to watch.
    pub fn disarm(&mut self) {
        self.armed = false;
    }

    /// The start took too long.
    #[must_use]
    pub fn is_overdue(&self, now: Instant) -> bool {
        self.armed && now.saturating_duration_since(self.started) >= WATCHDOG
    }
}

/// Opens `updater.toml` in the data folder.
#[must_use]
pub fn open_store(data: &Path, now: SystemTime) -> Store {
    let file = VersionedFile::new(data.join(STATE_FILE), STATE_SCHEMA);
    Store::open(file, now, |_, _| {}).0
}

/// Runs [`begin`] against the saved state and writes the count before returning, so a crash
/// right after still counts.
///
/// # Errors
///
/// The state could not be saved; the caller launches anyway.
pub fn guard_start(data: &Path, current: &str, now: SystemTime) -> (Start, io::Result<()>) {
    let mut store = open_store(data, now);
    let mut state = UpdaterState::from_table(store.table());
    let decision = begin(&mut state, current);
    let table = state.to_table();
    store.update(|t| *t = table);
    let saved = store.flush().map_err(io::Error::other);
    (decision, saved)
}

/// Puts the previous single-file version (macOS bundle archive or `AppImage`) back in place.
///
/// # Errors
///
/// The file could not be moved.
pub fn restore_file(previous: &Path, current: &Path) -> io::Result<()> {
    std::fs::rename(previous, current)
}

/// Where the previous version's single file waits until the new one has started well.
#[must_use]
pub fn previous_file(data: &Path, version: &str) -> std::path::PathBuf {
    data.join("previous").join(version).join("Rooty")
}

/// Marks the start as successful and deletes the old version's files. Call once the main
/// window is shown and the settings are loaded.
pub fn mark_success(data: &Path, now: SystemTime) {
    // Started by the Windows launcher: it keeps its own count in `launcher.toml`.
    if let Some(file) = std::env::var_os(rooty_launcher::FILE_ENV).map(std::path::PathBuf::from)
        && let Some(root) = file.parent()
        && let Err(e) = rooty_launcher::mark_success(root)
    {
        tracing::warn!(error = %e, "could not tell the launcher the start succeeded");
    }
    let mut store = open_store(data, now);
    let mut state = UpdaterState::from_table(store.table());
    if state.previous_version.is_none() && state.failed_starts == 0 {
        return;
    }
    if let Some(old) = succeeded(&mut state) {
        let _ = std::fs::remove_dir_all(data.join("previous").join(old));
    }
    let table = state.to_table();
    store.update(|t| *t = table);
    if let Err(e) = store.flush() {
        tracing::warn!(error = %e, "could not record the successful start");
    }
}

/// Puts the previous version back (for an `AppImage`; other layouts do this in their own
/// launcher) and starts it. Returns without effect when that is not possible.
pub fn restore_and_relaunch(data: &Path, restore: &str) {
    let Some(appimage) = std::env::var_os("APPIMAGE").map(std::path::PathBuf::from) else {
        tracing::warn!(
            version = restore,
            "rollback is only done here for an AppImage"
        );
        return;
    };
    let previous = previous_file(data, restore);
    match restore_file(&previous, &appimage) {
        Ok(()) => {
            tracing::warn!(version = restore, "update rolled back");
            if let Err(e) = std::process::Command::new(&appimage).spawn() {
                tracing::warn!(error = %e, "could not start the restored version");
            }
            std::process::exit(0);
        }
        Err(e) => tracing::warn!(error = %e, "could not restore the previous version"),
    }
}

/// Starts the 60-second timer on a thread. If the start has not been marked successful by
/// then and this makes the second failure, the previous version is restored.
pub fn begin_watchdog(data: std::path::PathBuf, version: &'static str) {
    std::thread::spawn(move || {
        std::thread::sleep(WATCHDOG);
        let mut store = open_store(&data, SystemTime::now());
        let mut state = UpdaterState::from_table(store.table());
        if state.previous_version.is_none() {
            return; // marked successful in the meantime
        }
        let decision = watchdog_fired(&mut state, version);
        let table = state.to_table();
        store.update(|t| *t = table);
        let _ = store.flush();
        if let Some(Start::Rollback { restore, .. }) = decision {
            restore_and_relaunch(&data, &restore);
        }
    });
}

/// Applies a staged update before the start is counted (`AppImage`): the new file replaces the
/// running one and the old one is kept for a rollback.
pub fn apply_pending(data: &Path, installed: &Path, running: &str, now: SystemTime) {
    let mut store = open_store(data, now);
    let mut state = UpdaterState::from_table(store.table());
    match crate::update_flow::apply_staged(&mut state, data, installed, running) {
        Ok(Some(version)) => tracing::info!(version, "update applied"),
        Ok(None) => return,
        Err(e) => tracing::warn!(error = %e, "could not apply the staged update"),
    }
    let table = state.to_table();
    store.update(|t| *t = table);
    if let Err(e) = store.flush() {
        tracing::warn!(error = %e, "could not save the update state");
    }
}
