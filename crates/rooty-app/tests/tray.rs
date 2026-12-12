//! The tray icon's rules: health indicator, close-to-tray, unsupported Linux desktops and
//! the quit confirmation (FR-017c).
#![allow(clippy::unwrap_used)]

use rooty_app::tray::{
    CloseAction, MenuAction, Overall, Support, effective_behavior, menu, menu_action,
    on_window_closed, overall, quit,
};
use rooty_inventory::sort::HealthClass as H;
use rooty_settings::settings::CloseBehavior;

#[test]
fn the_icon_shows_the_worst_state() {
    assert_eq!(overall([]), Overall::AllOk, "nothing monitored");
    assert_eq!(
        overall([H::Ok, H::Off, H::Stale, H::Unavailable]),
        Overall::AllOk
    );
    assert_eq!(
        overall([H::Ok, H::OverThreshold]),
        Overall::SomeOverThreshold
    );
    assert_eq!(
        overall([H::OverThreshold, H::Unreachable, H::Ok]),
        Overall::SomeUnreachable
    );
    assert_eq!(overall([H::KeyChanged]), Overall::SomeUnreachable);
}

#[test]
fn each_state_has_its_own_tooltip() {
    let ids = [
        Overall::AllOk,
        Overall::SomeOverThreshold,
        Overall::SomeUnreachable,
    ]
    .map(Overall::message_id);
    assert_eq!(ids.len(), 3);
    assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
}

#[test]
fn closing_the_window_quits_by_default_and_hides_when_asked() {
    let s = Support::Available;
    assert_eq!(
        on_window_closed(CloseBehavior::Quit, s, 0),
        CloseAction::Quit
    );
    assert_eq!(
        on_window_closed(CloseBehavior::Quit, s, 3),
        CloseAction::ConfirmQuit(3)
    );
    assert_eq!(
        on_window_closed(CloseBehavior::Tray, s, 3),
        CloseAction::HideToTray
    );
    assert_eq!(
        on_window_closed(CloseBehavior::Tray, s, 0),
        CloseAction::HideToTray
    );
}

#[test]
fn without_a_tray_the_setting_is_disabled_with_an_explanation_and_closing_quits() {
    let none = Support::detect(true, false);
    assert_eq!(none, Support::Unavailable);
    assert!(!none.can_enable());
    assert_eq!(none.explanation(), Some("tray-unsupported"));
    assert_eq!(
        effective_behavior(CloseBehavior::Tray, none),
        CloseBehavior::Quit
    );
    assert_eq!(
        on_window_closed(CloseBehavior::Tray, none, 2),
        CloseAction::ConfirmQuit(2)
    );
    assert_eq!(Support::detect(true, true), Support::Available);
    assert_eq!(
        Support::detect(false, false),
        Support::Available,
        "Windows and macOS"
    );
    assert_eq!(Support::Available.explanation(), None);
}

#[test]
fn quitting_from_the_tray_asks_the_same_question() {
    assert_eq!(quit(0), CloseAction::Quit);
    assert_eq!(quit(4), CloseAction::ConfirmQuit(4));
}

#[test]
fn the_menu_reopens_the_window_and_quits() {
    let items = menu(Overall::SomeUnreachable);
    assert_eq!(items[0].label, "tray-health-down");
    assert!(!items[0].enabled);
    assert!(items[1].enabled && items[2].enabled);
    assert_eq!(menu_action("open"), Some(MenuAction::ShowWindow));
    assert_eq!(menu_action("quit"), Some(MenuAction::Quit));
    assert_eq!(menu_action("status"), None);
    assert_eq!(menu_action("nope"), None);
}
