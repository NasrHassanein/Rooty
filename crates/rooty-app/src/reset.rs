//! "Reset Rooty…" (FR-036): the exact list shown for confirmation, and the deletion. Only
//! Rooty's own folders are touched; nothing under `~/.ssh` ever is.

use std::io;
use std::path::{Path, PathBuf};

use rooty_settings::Paths;

/// What Reset will do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetPlan {
    /// Folders removed with everything in them, outermost only.
    pub folders: Vec<PathBuf>,
    /// Folders left alone because they would touch the user's SSH files, with the reason.
    pub refused: Vec<PathBuf>,
    /// Also delete saved passwords and passphrases (unchecked by default).
    pub credentials: bool,
    /// Also remove the `rooty://` link registration (`AppImage`).
    pub unregister_links: bool,
}

/// What is deleted, by Fluent id, for the confirmation text.
pub const CATEGORIES: &[&str] = &[
    "reset-item-settings",
    "reset-item-keymap",
    "reset-item-themes",
    "reset-item-history",
    "reset-item-tabs",
    "reset-item-updater",
    "reset-item-logs",
    "reset-item-crash-reports",
];

fn touches(path: &Path, ssh: &Path, home: &Path) -> bool {
    // The path is, contains or lies inside `~/.ssh`, or is the home folder or above it.
    path.starts_with(ssh) || ssh.starts_with(path) || home.starts_with(path)
}

/// The plan for these folders. `credentials` is the user's choice, `link_registered` whether
/// the `AppImage` registered itself as the `rooty://` handler.
#[must_use]
pub fn plan(paths: &Paths, credentials: bool, link_registered: bool) -> ResetPlan {
    let home = paths
        .ssh
        .parent()
        .map_or_else(|| paths.ssh.clone(), Path::to_path_buf);
    let mut wanted: Vec<PathBuf> = Vec::new();
    for p in [&paths.config, &paths.state, &paths.data, &paths.logs] {
        if !wanted.contains(p) {
            wanted.push(p.clone());
        }
    }
    let (safe, refused): (Vec<PathBuf>, Vec<PathBuf>) = wanted
        .into_iter()
        .partition(|p| !p.as_os_str().is_empty() && !touches(p, &paths.ssh, &home));
    // On macOS the state and data folders live inside the config folder: remove the outer one.
    let folders = safe
        .iter()
        .filter(|p| !safe.iter().any(|o| o != *p && p.starts_with(o)))
        .cloned()
        .collect();
    ResetPlan {
        folders,
        refused,
        credentials,
        unregister_links: link_registered,
    }
}

/// What happened.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Folders that are gone.
    pub removed: Vec<PathBuf>,
    /// Folders that could not be removed, with the reason.
    pub failed: Vec<(PathBuf, String)>,
    /// Link registration or credential removal problems.
    pub other_errors: Vec<String>,
}

impl Report {
    /// Everything asked for was done.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.failed.is_empty() && self.other_errors.is_empty()
    }
}

/// Carries out the plan. The two closures remove the link registration and the saved
/// credentials; they run only when the plan asks for them.
pub fn execute(
    plan: &ResetPlan,
    unregister_links: impl FnOnce() -> io::Result<()>,
    remove_credentials: impl FnOnce() -> Result<(), String>,
) -> Report {
    let mut report = Report::default();
    if plan.unregister_links
        && let Err(e) = unregister_links()
    {
        report.other_errors.push(e.to_string());
    }
    if plan.credentials
        && let Err(e) = remove_credentials()
    {
        report.other_errors.push(e);
    }
    for folder in &plan.folders {
        match std::fs::remove_dir_all(folder) {
            Ok(()) => report.removed.push(folder.clone()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => report.removed.push(folder.clone()),
            Err(e) => report.failed.push((folder.clone(), e.to_string())),
        }
    }
    report
}
