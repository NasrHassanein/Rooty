//! Which SSH config to read, reading it, and reloading it when it changes (FR-001, FR-005;
//! research R10).
//!
//! Folders are watched rather than files, so editors that save by writing a new file and
//! renaming it over the old one are seen. Only changes to the config files themselves, to
//! `Include` targets, or inside folders an `Include` glob reads trigger a reload; other
//! files next to the config (such as `known_hosts`) do not.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use notify_debouncer_full::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use rooty_inventory::Inventory;
use rooty_sshconfig::ConfigSet;
use rooty_sshconfig::include::LoadOptions;

/// Quiet time before a burst of file events counts as one change.
pub const DEBOUNCE: Duration = Duration::from_millis(300);

/// The SSH folder: relative `Include` paths are read from here, as OpenSSH does for the
/// user config.
#[must_use]
pub fn ssh_dir(home: &Path) -> PathBuf {
    home.join(".ssh")
}

/// The config file to read: the `ssh.config_path` setting, or `~/.ssh/config` when empty
/// (FR-001). A leading `~` is the home folder.
#[must_use]
pub fn config_path(setting: &str, home: &Path) -> PathBuf {
    let setting = setting.trim();
    if setting.is_empty() {
        return ssh_dir(home).join("config");
    }
    rooty_sshconfig::include::expand_path(setting, home, home)
}

/// A read config and its hosts.
#[derive(Debug)]
pub struct Loaded {
    /// Parsed files.
    pub set: ConfigSet,
    /// Hosts and problems.
    pub inventory: Inventory,
}

/// Reads the config at `path`.
#[must_use]
pub fn load(path: &Path, home: &Path) -> Loaded {
    let set = ConfigSet::load(&LoadOptions {
        root: path.to_owned(),
        ssh_dir: ssh_dir(home),
        home: home.to_owned(),
    });
    let inventory = Inventory::from_config(&set);
    Loaded { set, inventory }
}

/// A path in the form used for comparing watch events with targets: canonical when it (or
/// its folder) exists. Windows may report a new file by its 8.3 short name and macOS by a
/// path through `/private`; both resolve to the same canonical path.
#[must_use]
pub fn comparable(path: &Path) -> PathBuf {
    // Canonicalize the nearest existing ancestor and put the missing rest back on.
    let mut missing = Vec::new();
    let mut current = path;
    loop {
        if let Ok(base) = std::fs::canonicalize(current) {
            return missing.iter().rev().fold(base, |acc, name| acc.join(name));
        }
        match (current.parent(), current.file_name()) {
            (Some(parent), Some(name)) => {
                missing.push(name.to_owned());
                current = parent;
            }
            _ => return path.to_owned(),
        }
    }
}

/// What a reload depends on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Targets {
    files: BTreeSet<PathBuf>,
    dirs: BTreeSet<PathBuf>,
}

impl Targets {
    /// From a loaded config.
    #[must_use]
    pub fn of(set: &ConfigSet) -> Self {
        Self {
            files: set.watch_files().iter().map(|p| comparable(p)).collect(),
            dirs: set.include_dirs.iter().map(|p| comparable(p)).collect(),
        }
    }

    /// Whether a change at `changed` can change the hosts: it is a config file or an
    /// `Include` glob folder, a file in such a folder, or a folder on the way to one
    /// (created or removed).
    #[must_use]
    pub fn is_relevant(&self, changed: &Path) -> bool {
        let changed = &comparable(changed);
        changed.parent().is_some_and(|p| self.dirs.contains(p))
            || self
                .files
                .iter()
                .chain(&self.dirs)
                .any(|t| t.starts_with(changed))
    }

    /// Folders to watch: for every target, its nearest existing folder (the target itself
    /// for an existing `Include` glob folder, otherwise the parent).
    #[must_use]
    pub fn folders(&self) -> BTreeSet<PathBuf> {
        let nearest = |start: &Path| start.ancestors().find(|a| a.is_dir()).map(Path::to_owned);
        let from_files = self
            .files
            .iter()
            .filter_map(|f| f.parent().and_then(nearest));
        let from_dirs = self.dirs.iter().filter_map(|d| nearest(d));
        from_files.chain(from_dirs).collect()
    }
}

/// Watches the config and calls back after a relevant change.
pub struct ConfigWatcher {
    debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
    targets: Arc<Mutex<Targets>>,
    watched: BTreeSet<PathBuf>,
}

impl std::fmt::Debug for ConfigWatcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigWatcher")
            .field("watched", &self.watched)
            .finish_non_exhaustive()
    }
}

impl ConfigWatcher {
    /// Starts watching what `set` depends on. `on_change` runs on the watcher's thread;
    /// it should only signal the UI to reload. Watcher errors also trigger it, since a
    /// re-read is always safe.
    ///
    /// # Errors
    /// The OS watcher could not be created.
    pub fn start(
        set: &ConfigSet,
        on_change: impl Fn() + Send + 'static,
    ) -> notify_debouncer_full::notify::Result<Self> {
        let targets = Arc::new(Mutex::new(Targets::of(set)));
        let shared = Arc::clone(&targets);
        let debouncer = new_debouncer(DEBOUNCE, None, move |result: DebounceEventResult| {
            let relevant = match result {
                Ok(events) => {
                    let t = shared.lock().unwrap_or_else(PoisonError::into_inner);
                    if std::env::var_os("ROOTY_WATCH_DEBUG").is_some() {
                        for e in &events {
                            eprintln!(
                                "watch event {:?} {:?} relevant={:?}",
                                e.kind,
                                e.paths,
                                e.paths.iter().map(|p| t.is_relevant(p)).collect::<Vec<_>>()
                            );
                        }
                        eprintln!("targets {t:?}");
                    }
                    events
                        .iter()
                        .flat_map(|e| e.paths.iter())
                        .any(|p| t.is_relevant(p))
                }
                Err(errors) => {
                    tracing::warn!(count = errors.len(), "config watcher errors; reloading");
                    true
                }
            };
            if relevant {
                on_change();
            }
        })?;
        let mut me = Self {
            debouncer,
            targets,
            watched: BTreeSet::new(),
        };
        me.rewatch(set);
        Ok(me)
    }

    /// Updates the watch set after a reload (includes may have changed).
    pub fn rewatch(&mut self, set: &ConfigSet) {
        let targets = Targets::of(set);
        let folders = targets.folders();
        *self.targets.lock().unwrap_or_else(PoisonError::into_inner) = targets;
        for gone in self.watched.difference(&folders) {
            // Fails when the folder was deleted; the watch is gone either way.
            let _ = self.debouncer.unwatch(gone);
        }
        let mut now = BTreeSet::new();
        for dir in folders {
            if self.watched.contains(&dir) {
                now.insert(dir);
                continue;
            }
            match self.debouncer.watch(&dir, RecursiveMode::NonRecursive) {
                Ok(()) => {
                    now.insert(dir);
                }
                Err(e) => tracing::warn!(dir = %dir.display(), error = %e, "cannot watch folder"),
            }
        }
        self.watched = now;
    }

    /// Folders being watched.
    #[must_use]
    pub fn watched(&self) -> &BTreeSet<PathBuf> {
        &self.watched
    }
}
