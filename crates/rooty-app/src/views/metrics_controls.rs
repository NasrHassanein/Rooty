//! The metrics controls (FR-018, FR-018a, FR-020, FR-024, FR-025): a toolbar menu for global
//! settings, items in the host and group context menus, and the choices they send. The rules
//! (limits, validation) are in [`crate::metrics_controls`]; the root view applies the actions.

use gpui::{App, ClickEvent, SharedString, Window};
use gpui_component::menu::{PopupMenu, PopupMenuItem, PopupMenuItem as Item};
use rooty_metrics::registry::MetricKind;
use rooty_settings::settings::MetricsSettings;

use crate::i18n::I18n;
use crate::metrics_controls::{Choice, Scope, enabled_choice};

/// What a metrics control asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetricsAction {
    /// Turn metrics on or off at a scope (`None` clears an override).
    SetEnabled(Scope, Option<bool>),
    /// Set a refresh interval in seconds (`None` clears an override).
    SetInterval(Scope, Option<i64>),
    /// Set a threshold for a host or globally (`None` clears a host override).
    SetThreshold(Scope, MetricKind, Option<i64>),
    /// Pause or resume all collection.
    SetPaused(bool),
    /// Power saving on or off.
    SetPowerSaving(bool),
    /// Probe a host whose key changed again (FR-016b).
    CheckAgain(String),
    /// Read the status summary aloud and focus the status area (FR-010b).
    AnnounceSummary,
}

/// Interval presets of the toolbar menu, in seconds.
pub const INTERVAL_PRESETS: [i64; 5] = [10, 30, 60, 300, 900];

/// Sends an action to whoever handles it.
pub type Send = std::rc::Rc<dyn Fn(MetricsAction, &mut Window, &mut App)>;

fn item(label: String, checked: bool, send: &Send, action: MetricsAction) -> PopupMenuItem {
    let send = std::rc::Rc::clone(send);
    Item::new(SharedString::from(label))
        .checked(checked)
        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            send(action.clone(), window, cx);
        })
}

/// The label of an interval preset: `10 s`, `30 s`, `1 min`, `5 min`, `15 min`.
#[must_use]
pub fn interval_label(secs: i64, i18n: &I18n) -> String {
    if secs >= 60 && secs % 60 == 0 {
        i18n.tr_text("metrics-ago-minutes", &[("n", (secs / 60).to_string())])
    } else {
        i18n.tr_text("metrics-ago-seconds", &[("n", secs.to_string())])
    }
}

/// The toolbar menu: all hosts on/off, pause, interval, power saving, summary.
pub fn toolbar_items(
    menu: PopupMenu,
    settings: &MetricsSettings,
    send: &Send,
    i18n: &I18n,
) -> PopupMenu {
    let mut menu = menu
        .item(item(
            i18n.tr("metrics-menu-all-hosts", &[]),
            settings.enabled,
            send,
            MetricsAction::SetEnabled(Scope::Global, Some(!settings.enabled)),
        ))
        .item(item(
            i18n.tr("metrics-menu-pause", &[]),
            settings.paused,
            send,
            MetricsAction::SetPaused(!settings.paused),
        ))
        .item(item(
            i18n.tr("metrics-menu-power-saving", &[]),
            settings.power_saving,
            send,
            MetricsAction::SetPowerSaving(!settings.power_saving),
        ))
        .separator();
    for secs in INTERVAL_PRESETS {
        menu = menu.item(item(
            i18n.tr_text(
                "metrics-menu-interval",
                &[("interval", interval_label(secs, i18n))],
            ),
            i64::from(settings.interval_secs) == secs,
            send,
            MetricsAction::SetInterval(Scope::Global, Some(secs)),
        ));
    }
    menu.separator().item(item(
        i18n.tr("metrics-menu-summary", &[]),
        false,
        send,
        MetricsAction::AnnounceSummary,
    ))
}

/// Items for one host's or group's context menu: on, off, or follow the setting above.
pub fn scope_items(
    menu: PopupMenu,
    settings: &MetricsSettings,
    scope: &Scope,
    send: &Send,
    i18n: &I18n,
) -> PopupMenu {
    let current = enabled_choice(settings, scope);
    let (on, off, inherit) = match scope {
        Scope::Group(_) => (
            "metrics-group-on",
            "metrics-group-off",
            "metrics-group-inherit",
        ),
        _ => (
            "metrics-host-on",
            "metrics-host-off",
            "metrics-host-inherit",
        ),
    };
    menu.separator()
        .item(item(
            i18n.tr(on, &[]),
            current == Choice::On,
            send,
            MetricsAction::SetEnabled(scope.clone(), Some(true)),
        ))
        .item(item(
            i18n.tr(off, &[]),
            current == Choice::Off,
            send,
            MetricsAction::SetEnabled(scope.clone(), Some(false)),
        ))
        .item(item(
            i18n.tr(inherit, &[]),
            current == Choice::Inherit,
            send,
            MetricsAction::SetEnabled(scope.clone(), None),
        ))
}
