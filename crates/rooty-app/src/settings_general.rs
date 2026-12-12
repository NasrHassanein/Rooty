//! The General settings page's view-model (FR-007a, FR-010e, FR-017c, FR-028b, FR-029,
//! FR-033a): each setting is a row of choices; the owner applies what is chosen.

use rooty_settings::settings::{AppearanceMode, CloseBehavior, LogLevel, RestoreTabs};
use rooty_settings::{AppSettings, UpdatesState};

use crate::tray::Support;

/// What the page edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct General {
    /// Light, dark or follow the OS.
    pub appearance: AppearanceMode,
    /// What closing the window does.
    pub close: CloseBehavior,
    /// Offer to reopen tabs at start.
    pub restore: RestoreTabs,
    /// Update setting (the administrator or install kind may override it).
    pub updates_enabled: bool,
    /// Log detail.
    pub log_level: LogLevel,
    /// `rooty://` handler (`AppImage` only).
    pub link_handler: bool,
}

impl General {
    /// Reads the page's values from the stored settings.
    #[must_use]
    pub const fn from_settings(s: &AppSettings) -> Self {
        Self {
            appearance: s.appearance_mode,
            close: s.close_behavior,
            restore: s.restore_tabs,
            updates_enabled: s.updates_enabled,
            log_level: s.log_level,
            link_handler: s.link_handler,
        }
    }

    /// Writes the values back.
    pub const fn write_to(&self, s: &mut AppSettings) {
        s.appearance_mode = self.appearance;
        s.close_behavior = self.close;
        s.restore_tabs = self.restore;
        s.updates_enabled = self.updates_enabled;
        s.log_level = self.log_level;
        s.link_handler = self.link_handler;
    }
}

/// What the page needs to know about this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Env {
    /// Whether a tray exists.
    pub tray: Support,
    /// Who decides about updates.
    pub updates: UpdatesState,
    /// Running as an `AppImage` (the link-handler row exists only then).
    pub appimage: bool,
}

/// One choice in a row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// Stored value.
    pub value: &'static str,
    /// Fluent id of its label.
    pub label: &'static str,
    /// Whether it is the current one.
    pub selected: bool,
    /// Whether it can be picked.
    pub enabled: bool,
}

/// A setting and its choices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Stable id (`appearance`, `close`, …).
    pub id: &'static str,
    /// Fluent id of the label.
    pub label: &'static str,
    /// The choices.
    pub choices: Vec<Choice>,
    /// Fluent id of an explanation shown under the row.
    pub note: Option<&'static str>,
}

fn choice(value: &'static str, label: &'static str, current: &str, enabled: bool) -> Choice {
    Choice {
        value,
        label,
        selected: value == current,
        enabled,
    }
}

fn on_off(
    id: &'static str,
    label: &'static str,
    on: bool,
    enabled: bool,
    note: Option<&'static str>,
) -> Row {
    let current = if on { "on" } else { "off" };
    Row {
        id,
        label,
        choices: vec![
            choice("on", "settings-on", current, enabled),
            choice("off", "settings-off", current, enabled),
        ],
        note,
    }
}

/// The note under the updates row, when someone other than the user decides.
#[must_use]
pub const fn updates_note(state: UpdatesState) -> Option<&'static str> {
    match state {
        UpdatesState::On | UpdatesState::OffByUser => None,
        UpdatesState::ManagedByAdministrator => Some("settings-updates-managed"),
        UpdatesState::FromPackageManager => Some("settings-updates-package"),
        UpdatesState::FromFlathub => Some("settings-updates-flathub"),
    }
}

/// The rows, in display order.
#[must_use]
pub fn rows(g: &General, env: &Env) -> Vec<Row> {
    let mut rows = vec![
        Row {
            id: "appearance",
            label: "settings-appearance",
            choices: vec![
                choice(
                    "system",
                    "settings-appearance-system",
                    g.appearance.as_str(),
                    true,
                ),
                choice(
                    "light",
                    "settings-appearance-light",
                    g.appearance.as_str(),
                    true,
                ),
                choice(
                    "dark",
                    "settings-appearance-dark",
                    g.appearance.as_str(),
                    true,
                ),
            ],
            note: None,
        },
        Row {
            id: "close",
            label: "settings-close",
            choices: vec![
                choice("quit", "settings-close-quit", g.close.as_str(), true),
                choice(
                    "tray",
                    "settings-close-tray",
                    g.close.as_str(),
                    env.tray.can_enable(),
                ),
            ],
            note: env.tray.explanation(),
        },
        Row {
            id: "restore",
            label: "settings-restore",
            choices: vec![
                choice("ask", "settings-restore-ask", g.restore.as_str(), true),
                choice("never", "settings-restore-never", g.restore.as_str(), true),
            ],
            note: None,
        },
        on_off(
            "updates",
            "settings-updates",
            env.updates.checks_for_updates(),
            env.updates.user_can_change(),
            updates_note(env.updates),
        ),
        Row {
            id: "log",
            label: "settings-log",
            choices: vec![
                choice("info", "settings-log-info", g.log_level.as_str(), true),
                choice("debug", "settings-log-debug", g.log_level.as_str(), true),
            ],
            note: None,
        },
    ];
    if env.appimage {
        rows.push(on_off(
            "links",
            "settings-links",
            g.link_handler,
            true,
            None,
        ));
    }
    rows
}

/// Why a choice was not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// No such row or value.
    Unknown,
    /// The row is locked (administrator, package manager) or the option is unavailable.
    Locked,
}

/// Applies a choice. Returns the changed values, or why it was refused.
///
/// # Errors
///
/// [`Refused`] for an unknown row or value, or a locked one.
pub fn apply(g: &General, env: &Env, row: &str, value: &str) -> Result<General, Refused> {
    let mut next = *g;
    match row {
        "appearance" => next.appearance = AppearanceMode::parse(value).ok_or(Refused::Unknown)?,
        "close" => {
            next.close = CloseBehavior::parse(value).ok_or(Refused::Unknown)?;
            if next.close == CloseBehavior::Tray && !env.tray.can_enable() {
                return Err(Refused::Locked);
            }
        }
        "restore" => next.restore = RestoreTabs::parse(value).ok_or(Refused::Unknown)?,
        "updates" => {
            if !env.updates.user_can_change() {
                return Err(Refused::Locked);
            }
            next.updates_enabled = parse_on_off(value)?;
        }
        "log" => next.log_level = LogLevel::parse(value).ok_or(Refused::Unknown)?,
        "links" if env.appimage => next.link_handler = parse_on_off(value)?,
        _ => return Err(Refused::Unknown),
    }
    Ok(next)
}

fn parse_on_off(value: &str) -> Result<bool, Refused> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(Refused::Unknown),
    }
}
