//! The Keyboard Shortcuts page's model, and the app's own action table against the rules.
#![allow(clippy::unwrap_used)]

use rooty_app::actions::{ACTIONS, known};
use rooty_app::i18n::I18n;
use rooty_app::settings_keymap::{
    Outcome, action_name, apply, check, duplicate_warning, explain, import_report, rows,
};
use rooty_settings::keymap::{Keymap, KeymapError, Preset, validate};

fn i18n() -> I18n {
    I18n::new(Some("en-US")).unwrap()
}

#[test]
fn the_apps_default_table_follows_its_own_rules_on_every_platform() {
    let known = known();
    for macos in [true, false] {
        for k in &known {
            let text = if macos { k.macos } else { k.other };
            if let Some(text) = text {
                assert!(
                    validate(&known, macos, k.id, text).is_ok(),
                    "{} {text}",
                    k.id
                );
            }
        }
        assert_eq!(Keymap::default().duplicates(&known, macos).len(), 0);
    }
    for id in rooty_settings::keymap::MUST_STAY_BOUND {
        assert!(known.iter().any(|k| k.id == *id));
    }
    assert_eq!(
        rooty_app::actions::MUST_STAY_BOUND,
        rooty_settings::keymap::MUST_STAY_BOUND
    );
}

#[test]
fn every_preset_is_valid_for_the_apps_actions() {
    let known = known();
    for preset in Preset::ALL {
        let map = Keymap {
            preset,
            ..Keymap::default()
        };
        for macos in [true, false] {
            for (id, stroke) in map.effective(&known, macos) {
                if let Some(s) = stroke {
                    assert!(
                        validate(&known, macos, &id, &s.text(macos)).is_ok(),
                        "{preset:?} {id}"
                    );
                }
            }
            assert_eq!(map.duplicates(&known, macos).len(), 0, "{preset:?}");
        }
    }
}

#[test]
fn there_is_a_row_per_action_with_its_shortcut() {
    let known = known();
    let rows = rows(&Keymap::default(), &known, false);
    assert_eq!(rows.len(), ACTIONS.len());
    let switcher = rows
        .iter()
        .find(|r| r.id == "host_switcher::Toggle")
        .unwrap();
    assert_eq!(switcher.shortcut.as_deref(), Some("Ctrl+Shift+K"));
    assert!(!switcher.changed && !switcher.locked);
    let welcome = rows.iter().find(|r| r.id == "app::ShowWelcome").unwrap();
    assert_eq!(welcome.shortcut, None);
    let on_mac = self::rows(&Keymap::default(), &known, true);
    assert_eq!(
        on_mac
            .iter()
            .find(|r| r.id == "metrics::TogglePause")
            .unwrap()
            .shortcut
            .as_deref(),
        Some("Cmd+Option+Shift+M")
    );
}

#[test]
fn the_always_bound_actions_are_locked() {
    let known = known();
    let locked: Vec<&str> = rows(&Keymap::default(), &known, false)
        .iter()
        .filter(|r| r.locked)
        .map(|r| r.id)
        .collect();
    assert_eq!(locked, ["hosts::Focus", "workspace::CycleFocus"]);
}

#[test]
fn a_change_marks_the_row_and_a_duplicate_names_the_other_action() {
    let known = known();
    let mut map = Keymap::default();
    let out = apply(&mut map, &known, false, "tabs::Close", "ctrl+shift+k");
    assert_eq!(
        out,
        Outcome::Applied {
            shared_with: vec!["host_switcher::Toggle".into()]
        }
    );
    let rows = rows(&map, &known, false);
    let close = rows.iter().find(|r| r.id == "tabs::Close").unwrap();
    assert_eq!(close.shortcut.as_deref(), Some("Ctrl+Shift+K"));
    assert!(close.changed);
    assert_eq!(close.shared_with, ["host_switcher::Toggle"]);
    let other = rows
        .iter()
        .find(|r| r.id == "host_switcher::Toggle")
        .unwrap();
    assert_eq!(other.shared_with, ["tabs::Close"]);
    assert!(!other.changed);
    let text = duplicate_warning(&["host_switcher::Toggle".into()], &i18n()).unwrap();
    assert!(text.contains("Go to host"), "{text}");
    assert_eq!(duplicate_warning(&[], &i18n()), None);
}

#[test]
fn a_refusal_changes_nothing_and_is_explained_in_words() {
    let known = known();
    let mut map = Keymap::default();
    let out = apply(&mut map, &known, false, "tabs::Close", "Ctrl+W");
    assert_eq!(
        out,
        Outcome::Refused(KeymapError::PlainCtrl("Ctrl+W".into()))
    );
    assert_eq!(map, Keymap::default());
    let text = explain(&KeymapError::PlainCtrl("Ctrl+W".into()), &i18n());
    assert!(text.contains("Ctrl+W") && text.contains("Shift"), "{text}");
    let locked = explain(&KeymapError::MustStayBound("hosts::Focus".into()), &i18n());
    assert!(locked.contains("Focus host overview"), "{locked}");
    assert_eq!(check(&known, false, "tabs::Close", "Ctrl+Shift+F4"), None);
    assert!(check(&known, false, "hosts::Focus", "").is_some());
}

#[test]
fn the_import_report_lists_each_skipped_entry() {
    let known = known();
    let text = "[bindings]\n\"tabs::Close\" = { other = \"Ctrl+W\" }\n\"no::Such\" = { other = \"Ctrl+Shift+J\" }\n";
    let (_, skipped) = Keymap::import(&known, text).unwrap();
    let report = import_report(&skipped, &i18n());
    assert_eq!(report.len(), 2);
    assert!(report.iter().any(|l| l.starts_with("tabs::Close:")));
    assert!(report.iter().any(|l| l.starts_with("no::Such:")));
    assert_eq!(action_name("tabs::Close", &i18n()), "Close tab");
}
