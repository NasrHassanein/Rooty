//! The welcome panel's model (FR-031, FR-032, FR-033a): shown once on first launch next to the
//! overview, reopenable from the Help menu. It shows the config path found (or empty-state
//! guidance), the crash-reporting choice with "off" preselected, the `rooty://` opt-in for the
//! `AppImage` only (unchecked), and three tips.

use rooty_settings::AppSettings;
use rooty_settings::settings::CrashReports;

/// Fluent ids of the three tips, in order: host switcher, focus cycling, close to tray.
pub const TIPS: [&str; 3] = [
    "welcome-tip-switcher",
    "welcome-tip-focus",
    "welcome-tip-tray",
];

/// What the panel says about the SSH config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigLine {
    /// Found at this path (shown with `~`).
    Found(String),
    /// Not found at this path: the overview's empty-state guidance applies.
    Missing(String),
}

/// Panel state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Welcome {
    /// The config line.
    pub config: ConfigLine,
    /// Crash reports checkbox (FR-031): checked only if the user turned it on.
    pub crash_reports: bool,
    /// The link-handler checkbox, offered only in the `AppImage` (FR-033a).
    pub link_handler: Option<bool>,
}

/// Whether the panel opens by itself at start-up.
#[must_use]
pub fn show_at_start(prefs: &AppSettings) -> bool {
    !prefs.welcome_shown
}

impl Welcome {
    /// The panel for the current preferences. `appimage` is whether Rooty runs as an
    /// `AppImage`; `link_registered` whether the handler is registered now.
    #[must_use]
    pub fn new(
        prefs: &AppSettings,
        config: ConfigLine,
        appimage: bool,
        link_registered: bool,
    ) -> Self {
        Self {
            config,
            crash_reports: prefs.crash_reports == CrashReports::On,
            link_handler: appimage.then_some(prefs.link_handler && link_registered),
        }
    }

    /// Records that the panel was shown, so it does not open again by itself.
    pub fn mark_shown(prefs: &mut AppSettings) {
        prefs.welcome_shown = true;
    }

    /// Ticks or clears crash reporting and stores the choice.
    pub fn set_crash_reports(&mut self, on: bool, prefs: &mut AppSettings) {
        self.crash_reports = on;
        prefs.crash_reports = if on {
            CrashReports::On
        } else {
            CrashReports::Off
        };
    }

    /// Ticks or clears the link handler (`AppImage` only) and stores the choice. Returns
    /// whether the registration must change (the caller registers or unregisters).
    pub fn set_link_handler(&mut self, on: bool, prefs: &mut AppSettings) -> bool {
        let Some(current) = self.link_handler.as_mut() else {
            return false;
        };
        let changed = *current != on;
        *current = on;
        prefs.link_handler = on;
        changed
    }

    /// Closes the panel. Without a choice crash reporting stays off (FR-032).
    pub fn dismiss(&self, prefs: &mut AppSettings) {
        Self::mark_shown(prefs);
        if prefs.crash_reports == CrashReports::Unset {
            prefs.crash_reports = CrashReports::Off;
        }
    }
}
