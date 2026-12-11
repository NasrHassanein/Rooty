//! Remembering open tabs and offering to reopen them (FR-017d). The layout is written on
//! every tab change, so it is current even after a crash; quitting does not clear it.

use std::path::Path;
use std::time::SystemTime;

use rooty_settings::settings::RestoreTabs;
use rooty_settings::tab_layout::{FILE_NAME, RestorePlan, SCHEMA_VERSION, TabLayout};
use rooty_settings::versioned::VersionedFile;

use crate::i18n::I18n;

/// The layout file.
#[derive(Debug)]
pub struct LayoutStore {
    file: VersionedFile,
}

impl LayoutStore {
    /// Opens `<state>/session-layout.toml` and reads the last layout (empty if none).
    #[must_use]
    pub fn load(state_dir: &Path, now: SystemTime) -> (Self, TabLayout) {
        let mut file = VersionedFile::new(state_dir.join(FILE_NAME), SCHEMA_VERSION);
        let (table, _) = file.load(now, |_, _| {});
        (Self { file }, TabLayout::from_table(&table))
    }

    /// Writes the layout; failures are logged (the next change tries again).
    pub fn save(&self, layout: &TabLayout) {
        if let Err(e) = self.file.save(&layout.to_table()) {
            tracing::warn!(error = ?e, "tab layout not saved");
        }
    }
}

/// What to offer at start, if anything: nothing when the user said "never", or when no tab
/// was open.
#[must_use]
pub fn offer(
    layout: &TabLayout,
    choice: RestoreTabs,
    in_config: &dyn Fn(&str) -> bool,
) -> Option<RestorePlan> {
    if choice == RestoreTabs::Never {
        return None;
    }
    let plan = layout.restore_plan(in_config);
    (!plan.is_empty()).then_some(plan)
}

/// The offer's lines: what will be reopened, and what is skipped because it left the config.
#[must_use]
pub fn offer_lines(plan: &RestorePlan, i18n: &I18n) -> Vec<String> {
    let mut lines = Vec::new();
    if !plan.reopen.is_empty() {
        lines.push(i18n.tr(
            "restore-body",
            &[
                ("count", plan.reopen.len().into()),
                ("hosts", plan.reopen.join(", ").into()),
            ],
        ));
    }
    if !plan.skipped.is_empty() {
        lines.push(i18n.tr(
            "restore-skipped",
            &[("hosts", plan.skipped.join(", ").into())],
        ));
    }
    lines
}
