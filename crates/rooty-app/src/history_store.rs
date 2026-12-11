//! The connection history as the app uses it (FR-017i, FR-038; research R33): loaded once at
//! start (sessions left `running` become "ended unexpectedly", old records pruned), updated
//! as sessions start and end, saved through the versioned store, and turned into the
//! recency map used by search ranking and the switcher (FR-009).

use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rooty_settings::history::{self, EndReason, History, Record, RecordId};
use rooty_settings::versioned::{SaveError, Store, VersionedFile};

/// The history plus its file.
#[derive(Debug)]
pub struct HistoryStore {
    store: Store,
    history: History,
}

impl HistoryStore {
    /// Loads `<state>/history.toml`, recovers sessions left running by a previous run, and
    /// prunes old records. Problems are logged; loading never fails.
    #[must_use]
    pub fn load(state_dir: &Path, now: SystemTime) -> Self {
        let file = VersionedFile::new(state_dir.join(history::FILE_NAME), history::SCHEMA_VERSION);
        let (store, _outcome) = Store::open(file, now, |_, _| {});
        let (mut history, warnings) = History::from_table(store.table());
        for w in &warnings {
            tracing::warn!(%w, "history record skipped");
        }
        let recovered = history.recover();
        if recovered > 0 {
            tracing::info!(
                recovered,
                "sessions from the previous run marked as ended unexpectedly"
            );
        }
        let pruned = history.prune(now);
        let mut me = Self { store, history };
        if recovered > 0 || pruned {
            me.write();
        }
        me
    }

    /// The records.
    #[must_use]
    pub fn history(&self) -> &History {
        &self.history
    }

    /// Alias → last connection start in seconds since 1970 (larger = newer).
    #[must_use]
    pub fn recency(&self) -> HashMap<String, u64> {
        self.history
            .last_connected()
            .into_iter()
            .map(|(host, t)| {
                (
                    host,
                    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
                )
            })
            .collect()
    }

    /// A session started.
    pub fn start(&mut self, host: &str, now: SystemTime) -> RecordId {
        let id = self.history.start(host, now);
        self.write();
        id
    }

    /// A session ended.
    pub fn end(&mut self, id: RecordId, end: EndReason, now: SystemTime) {
        self.history.end(id, end, now);
        self.write();
    }

    /// Every 5 minutes while sessions run (R33).
    pub fn update_running(&mut self, now: SystemTime) {
        if self.history.update_running(now) {
            self.write();
        }
    }

    /// The config changed: mark or unmark orphaned aliases (FR-038).
    pub fn sync_orphans(&mut self, in_config: &dyn Fn(&str) -> bool, now: SystemTime) {
        if self.history.sync_orphans(in_config, now) {
            self.write();
        }
    }

    /// "Clear history" for one host (running records are kept).
    pub fn clear_host(&mut self, host: &str) {
        self.history.clear_host(host);
        self.write();
    }

    /// "Clear all history".
    pub fn clear_all(&mut self) {
        self.history.clear_all();
        self.write();
    }

    /// The records of one host, newest first.
    #[must_use]
    pub fn for_host(&self, host: &str) -> Vec<&Record> {
        self.history.for_host(host)
    }

    fn write(&mut self) {
        let table = self.history.to_table();
        self.store.update(|t| *t = table);
        if let Err(e) = self.flush() {
            tracing::warn!(error = %e, "history not saved; will retry");
        }
    }

    /// Saves if there are unsaved changes (also called by the retry timer, R31).
    ///
    /// # Errors
    /// The file could not be written; the store stays dirty.
    pub fn flush(&mut self) -> Result<(), SaveError> {
        self.store.flush()
    }

    /// Whether a save is pending.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.store.is_dirty()
    }
}
