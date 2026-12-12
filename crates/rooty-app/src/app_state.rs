//! Everything the running app holds outside the UI: folders, settings, notices, theme.
//! Kept free of GPUI so it can be tested directly; the root view owns one `AppState`.

use crate::history_store::HistoryStore;
use std::rc::Rc;
use std::time::SystemTime;

use rooty_settings::settings::{AppSettings, SCHEMA_VERSION};
use rooty_settings::{
    AdminPolicy, InstallKind, LoadOutcome, Paths, Store, UpdatesState, VersionedFile,
};

use crate::i18n::I18n;
use crate::notices::{NoticeContent, NoticeKind, NoticeRegistry};
use crate::save_monitor::SaveMonitor;
use crate::theme::{OsAppearance, ThemeController};

/// Name of the settings file in the config folder.
pub const SETTINGS_FILE: &str = "settings.toml";

/// Application state.
#[derive(Debug)]
pub struct AppState {
    /// Rooty's folders.
    pub paths: Paths,
    /// `settings.toml` as stored.
    pub settings: Store,
    /// `settings.toml` as typed values.
    pub prefs: AppSettings,
    /// Notices shown in the notice area.
    pub notices: NoticeRegistry,
    /// Retries failed saves.
    pub save_monitor: SaveMonitor,
    /// Messages and number/date formatting.
    pub i18n: Rc<I18n>,
    /// Colors in effect.
    pub theme: ThemeController,
    /// Whether and how updates are checked.
    pub updates: UpdatesState,
    /// Connection history (FR-017i).
    pub history: HistoryStore,
    /// `keymap.toml` as stored.
    pub keymap_store: Store,
    /// The user's shortcut overrides (FR-010f).
    pub keymap: rooty_settings::keymap::Keymap,
}

impl AppState {
    /// Loads settings from `paths.config` and builds the state. Problems with the settings
    /// file become notices or log entries; loading never fails.
    #[must_use]
    pub fn load(
        paths: Paths,
        install: InstallKind,
        policy: AdminPolicy,
        i18n: I18n,
        os: OsAppearance,
        now: SystemTime,
    ) -> Self {
        let file = VersionedFile::new(paths.config.join(SETTINGS_FILE), SCHEMA_VERSION);
        let (settings, outcome) = Store::open(file, now, |_, _| {});
        let (prefs, warnings) = AppSettings::from_table(settings.table());
        for w in &warnings {
            tracing::warn!(key = %w.key, "settings value ignored");
        }
        let mut notices = NoticeRegistry::new();
        match &outcome {
            LoadOutcome::Corrupt { kept, reason } => {
                tracing::warn!(%reason, "settings file reset");
                let kept = kept
                    .as_ref()
                    .map_or_else(String::new, |p| p.display().to_string());
                notices.raise(
                    NoticeKind::FileReset,
                    NoticeContent::new("notice-file-reset")
                        .arg("file", settings.file().path().display().to_string())
                        .arg("kept", kept),
                    now,
                );
            }
            LoadOutcome::Newer { found } => {
                tracing::info!(
                    found,
                    "settings file is from a newer Rooty; saving to a copy"
                );
            }
            LoadOutcome::Upgraded { from, .. } => tracing::info!(from, "settings file upgraded"),
            LoadOutcome::Missing | LoadOutcome::Current => {}
        }
        let theme = ThemeController::new(prefs.appearance_mode, &prefs.accent, os);
        let updates = UpdatesState::resolve(prefs.updates_enabled, policy, install);
        let history = HistoryStore::load(&paths.state, now);
        let keymap_file = VersionedFile::new(
            paths.config.join(rooty_settings::keymap::FILE_NAME),
            rooty_settings::keymap::SCHEMA_VERSION,
        );
        let (keymap_store, _) = Store::open(keymap_file, now, |_, _| {});
        let (keymap, skipped) = rooty_settings::keymap::Keymap::from_table(
            &crate::actions::known(),
            keymap_store.table(),
        );
        for s in &skipped {
            tracing::warn!(action = %s.action, "keymap entry ignored");
        }
        Self {
            keymap_store,
            keymap,
            history,
            paths,
            settings,
            prefs,
            notices,
            save_monitor: SaveMonitor::default(),
            i18n: Rc::new(i18n),
            theme,
            updates,
        }
    }
}
