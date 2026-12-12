//! The tray icon's rules (FR-017c; research R12): the overall health shown by the icon, what
//! closing the main window does, whether a tray exists at all, and the menu. Drawing the icon
//! is done elsewhere; everything here is plain data so it can be tested.

use rooty_inventory::sort::HealthClass;
use rooty_settings::settings::CloseBehavior;

/// The icon's overall state (FR-017c).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Overall {
    /// Every monitored host is fine, or none is monitored.
    AllOk,
    /// At least one host is over a threshold.
    SomeOverThreshold,
    /// At least one host is unreachable (or its key changed).
    SomeUnreachable,
}

impl Overall {
    /// Fluent id of the tooltip.
    #[must_use]
    pub const fn message_id(self) -> &'static str {
        match self {
            Self::AllOk => "tray-health-ok",
            Self::SomeOverThreshold => "tray-health-warn",
            Self::SomeUnreachable => "tray-health-down",
        }
    }
}

/// The worst state among the hosts' health classes.
#[must_use]
pub fn overall(classes: impl IntoIterator<Item = HealthClass>) -> Overall {
    classes.into_iter().fold(Overall::AllOk, |worst, class| {
        let this = match class {
            HealthClass::KeyChanged | HealthClass::Unreachable => Overall::SomeUnreachable,
            HealthClass::OverThreshold => Overall::SomeOverThreshold,
            _ => Overall::AllOk,
        };
        worst.max(this)
    })
}

/// Whether this desktop can show a tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    /// A tray exists.
    Available,
    /// None does; the setting is disabled and says why.
    Unavailable,
}

impl Support {
    /// Windows and macOS always have one; Linux only when a status-notifier host is running.
    #[must_use]
    pub const fn detect(is_linux: bool, status_notifier_host: bool) -> Self {
        if is_linux && !status_notifier_host {
            Self::Unavailable
        } else {
            Self::Available
        }
    }

    /// Fluent id of the explanation shown beside the disabled setting.
    #[must_use]
    pub const fn explanation(self) -> Option<&'static str> {
        match self {
            Self::Available => None,
            Self::Unavailable => Some("tray-unsupported"),
        }
    }

    /// Whether the user may turn the setting on.
    #[must_use]
    pub const fn can_enable(self) -> bool {
        matches!(self, Self::Available)
    }
}

/// What the setting does in practice: without a tray, closing always quits.
#[must_use]
pub const fn effective_behavior(setting: CloseBehavior, support: Support) -> CloseBehavior {
    match (setting, support) {
        (CloseBehavior::Tray, Support::Available) => CloseBehavior::Tray,
        _ => CloseBehavior::Quit,
    }
}

/// What to do when the main window is closed or quit is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    /// Hide the window; sessions and metrics keep running.
    HideToTray,
    /// Quit at once.
    Quit,
    /// Ask first: this many sessions are open.
    ConfirmQuit(usize),
}

/// Closing the main window.
#[must_use]
pub fn on_window_closed(
    setting: CloseBehavior,
    support: Support,
    open_sessions: usize,
) -> CloseAction {
    match effective_behavior(setting, support) {
        CloseBehavior::Tray => CloseAction::HideToTray,
        CloseBehavior::Quit => quit(open_sessions),
    }
}

/// Quit from the tray menu or the app menu: the same confirmation either way (FR-017b).
#[must_use]
pub const fn quit(open_sessions: usize) -> CloseAction {
    if open_sessions == 0 {
        CloseAction::Quit
    } else {
        CloseAction::ConfirmQuit(open_sessions)
    }
}

/// A tray menu entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Item {
    /// Stable id the menu event carries.
    pub id: &'static str,
    /// Fluent id of the label.
    pub label: &'static str,
    /// Whether it can be chosen.
    pub enabled: bool,
}

/// The menu: a status line that cannot be chosen, reopen, and quit.
#[must_use]
pub fn menu(health: Overall) -> [Item; 3] {
    [
        Item {
            id: "status",
            label: health.message_id(),
            enabled: false,
        },
        Item {
            id: "open",
            label: "tray-open",
            enabled: true,
        },
        Item {
            id: "quit",
            label: "tray-quit",
            enabled: true,
        },
    ]
}

/// What a menu choice means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    /// Show the main window again.
    ShowWindow,
    /// Quit (with the usual confirmation).
    Quit,
}

/// Maps a menu item id to its action; the status line and unknown ids do nothing.
#[must_use]
pub fn menu_action(id: &str) -> Option<MenuAction> {
    match id {
        "open" => Some(MenuAction::ShowWindow),
        "quit" => Some(MenuAction::Quit),
        _ => None,
    }
}

/// Whether a status-notifier host (a tray) is running on this Linux session.
#[must_use]
pub fn linux_has_status_notifier_host() -> bool {
    std::process::Command::new("busctl")
        .args(["--user", "--no-pager", "list"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("org.kde.StatusNotifierWatcher"))
}
