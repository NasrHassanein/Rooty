//! The General settings page: managed updates, tray availability, the `AppImage` link
//! handler and the choices themselves (FR-010e, FR-017c, FR-028b, FR-033a).
#![allow(clippy::unwrap_used)]

use rooty_app::settings_general::{Env, General, Refused, apply, rows, updates_note};
use rooty_app::tray::Support;
use rooty_settings::settings::{AppearanceMode, CloseBehavior, LogLevel, RestoreTabs};
use rooty_settings::{AppSettings, UpdatesState};

fn env() -> Env {
    Env {
        tray: Support::Available,
        updates: UpdatesState::On,
        appimage: false,
    }
}

fn general() -> General {
    General::from_settings(&AppSettings::default())
}

fn selected(rows: &[rooty_app::settings_general::Row], id: &str) -> &'static str {
    rows.iter()
        .find(|r| r.id == id)
        .unwrap()
        .choices
        .iter()
        .find(|c| c.selected)
        .unwrap()
        .value
}

#[test]
fn rows_show_the_stored_values() {
    let r = rows(&general(), &env());
    assert_eq!(selected(&r, "appearance"), "system");
    assert_eq!(selected(&r, "close"), "quit");
    assert_eq!(selected(&r, "restore"), "ask");
    assert_eq!(selected(&r, "updates"), "on");
    assert_eq!(selected(&r, "log"), "info");
}

#[test]
fn the_link_handler_row_exists_only_in_an_appimage() {
    assert!(rows(&general(), &env()).iter().all(|r| r.id != "links"));
    let e = Env {
        appimage: true,
        ..env()
    };
    let r = rows(&general(), &e);
    assert_eq!(selected(&r, "links"), "off");
    let g = apply(&general(), &e, "links", "on").unwrap();
    assert!(g.link_handler);
    assert_eq!(
        apply(&general(), &env(), "links", "on"),
        Err(Refused::Unknown)
    );
}

#[test]
fn an_administrator_locks_updates_and_the_page_says_so() {
    let e = Env {
        updates: UpdatesState::ManagedByAdministrator,
        ..env()
    };
    let r = rows(&general(), &e);
    let row = r.iter().find(|r| r.id == "updates").unwrap();
    assert!(row.choices.iter().all(|c| !c.enabled));
    assert_eq!(row.note, Some("settings-updates-managed"));
    assert_eq!(selected(&r, "updates"), "off");
    assert_eq!(apply(&general(), &e, "updates", "on"), Err(Refused::Locked));
}

#[test]
fn package_managers_and_flathub_own_updates() {
    assert_eq!(
        updates_note(UpdatesState::FromPackageManager),
        Some("settings-updates-package")
    );
    assert_eq!(
        updates_note(UpdatesState::FromFlathub),
        Some("settings-updates-flathub")
    );
    assert_eq!(updates_note(UpdatesState::On), None);
    assert_eq!(updates_note(UpdatesState::OffByUser), None);
    let e = Env {
        updates: UpdatesState::FromFlathub,
        ..env()
    };
    assert_eq!(
        apply(&general(), &e, "updates", "off"),
        Err(Refused::Locked)
    );
}

#[test]
fn the_user_can_turn_updates_off_and_on() {
    let off = apply(&general(), &env(), "updates", "off").unwrap();
    assert!(!off.updates_enabled);
    let e = Env {
        updates: UpdatesState::OffByUser,
        ..env()
    };
    let r = rows(&off, &e);
    assert_eq!(selected(&r, "updates"), "off");
    assert!(apply(&off, &e, "updates", "on").unwrap().updates_enabled);
}

#[test]
fn without_a_tray_that_choice_is_disabled_and_explained() {
    let e = Env {
        tray: Support::Unavailable,
        ..env()
    };
    let r = rows(&general(), &e);
    let close = r.iter().find(|r| r.id == "close").unwrap();
    assert_eq!(close.note, Some("tray-unsupported"));
    let tray = close.choices.iter().find(|c| c.value == "tray").unwrap();
    assert!(!tray.enabled);
    assert_eq!(apply(&general(), &e, "close", "tray"), Err(Refused::Locked));
    assert_eq!(
        apply(&general(), &env(), "close", "tray").unwrap().close,
        CloseBehavior::Tray
    );
}

#[test]
fn choices_are_applied_and_written_back() {
    let g = apply(&general(), &env(), "appearance", "dark").unwrap();
    let g = apply(&g, &env(), "restore", "never").unwrap();
    let g = apply(&g, &env(), "log", "debug").unwrap();
    let mut s = AppSettings::default();
    g.write_to(&mut s);
    assert_eq!(s.appearance_mode, AppearanceMode::Dark);
    assert_eq!(s.restore_tabs, RestoreTabs::Never);
    assert_eq!(s.log_level, LogLevel::Debug);
    assert_eq!(General::from_settings(&s), g);
}

#[test]
fn unknown_rows_and_values_are_refused() {
    assert_eq!(
        apply(&general(), &env(), "nope", "on"),
        Err(Refused::Unknown)
    );
    assert_eq!(
        apply(&general(), &env(), "appearance", "purple"),
        Err(Refused::Unknown)
    );
    assert_eq!(
        apply(&general(), &env(), "updates", "maybe"),
        Err(Refused::Unknown)
    );
}
