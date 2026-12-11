//! T028: command palette view model, plus the action registry it lists
//! (contracts/keyboard-shortcuts.md).
#![allow(clippy::unwrap_used)]

use std::collections::HashSet;

use rooty_app::actions::{ACTIONS, MUST_STAY_BOUND, find};
use rooty_app::command_palette::{Entry, Palette};
use rooty_app::i18n::I18n;

fn entries(macos: bool, unavailable: &[&str]) -> Vec<Entry> {
    let t = I18n::new(Some("en-US")).unwrap();
    ACTIONS
        .iter()
        .map(|a| Entry {
            action: a.id,
            title: t.tr(&a.title_id(), &[]),
            shortcut: a.shortcut(macos).map(str::to_owned),
            available: !unavailable.contains(&a.id),
        })
        .collect()
}

#[test]
fn lists_every_action_with_its_shortcut() {
    let p = Palette::new(entries(false, &[]));
    let r = p.results();
    assert_eq!(r.len(), ACTIONS.len());
    let focus = r.iter().find(|e| e.action == "hosts::Focus").unwrap();
    assert_eq!(focus.title, "Focus host overview");
    assert_eq!(focus.shortcut.as_deref(), Some("Ctrl+Shift+1"));
    let mac = Palette::new(entries(true, &[]));
    let focus = mac
        .results()
        .into_iter()
        .find(|e| e.action == "hosts::Focus")
        .unwrap();
    assert_eq!(focus.shortcut.as_deref(), Some("Cmd+1"));
    let welcome = r.iter().find(|e| e.action == "app::ShowWelcome").unwrap();
    assert_eq!(welcome.shortcut, None, "menu-only actions are listed too");
}

#[test]
fn fuzzy_filter_ranks_best_match_first() {
    let mut p = Palette::new(entries(false, &[]));
    p.set_query("setngs");
    assert_eq!(p.results()[0].action, "app::Settings");
    p.set_query("close tab");
    assert_eq!(p.results()[0].action, "tabs::Close");
    p.set_query("QUIT");
    assert_eq!(p.results()[0].action, "app::Quit", "case-insensitive");
    p.set_query("zzzzqqq");
    assert_eq!(p.results().len(), 0);
    assert_eq!(p.confirm(), None);
    p.set_query("  ");
    assert_eq!(p.results().len(), ACTIONS.len());
}

#[test]
fn runs_the_selected_action() {
    let mut p = Palette::new(entries(false, &[]));
    p.set_query("next tab");
    assert_eq!(p.confirm(), Some("tabs::Next"));
    p.set_query("");
    p.move_selection(-1);
    assert_eq!(p.selected(), ACTIONS.len() - 1, "wraps around");
    assert_eq!(p.confirm(), Some(ACTIONS[ACTIONS.len() - 1].id));
    p.move_selection(1);
    assert_eq!(p.selected(), 0);
}

#[test]
fn unavailable_actions_are_shown_disabled_and_do_not_run() {
    let mut p = Palette::new(entries(false, &["tabs::Reconnect"]));
    p.set_query("reconnect");
    let first = p.results()[0];
    assert_eq!(first.action, "tabs::Reconnect");
    assert!(!first.available);
    assert_eq!(p.confirm(), None);
}

#[test]
fn every_action_has_a_title() {
    let t = I18n::new(Some("en-US")).unwrap();
    for a in ACTIONS {
        assert!(
            t.has(&a.title_id()),
            "missing {} for {}",
            a.title_id(),
            a.id
        );
    }
}

#[test]
fn default_shortcuts_follow_the_contract_rules() {
    let mut seen_other = HashSet::new();
    let mut seen_mac = HashSet::new();
    for a in ACTIONS {
        if let Some(k) = a.other {
            assert!(seen_other.insert(k), "{k} used twice");
            let tab = k == "Ctrl+Tab";
            assert!(
                tab || k.contains("Shift"),
                "{}: {k} must use Ctrl+Shift",
                a.id
            );
            assert!(!k.contains("Cmd"), "{k}");
        }
        if let Some(k) = a.macos {
            assert!(seen_mac.insert(k), "{k} used twice on macOS");
            for reserved in ["Cmd+M", "Cmd+H", "Cmd+Tab", "Cmd+Space"] {
                assert_ne!(k, reserved, "{} overrides a system shortcut", a.id);
            }
        }
    }
    for id in MUST_STAY_BOUND {
        let a = find(id).unwrap();
        assert!(a.macos.is_some() && a.other.is_some(), "{id}");
    }
    assert!(find("no::Such").is_none());
}

#[test]
fn shortcuts_convert_to_gpui_keystrokes() {
    use rooty_app::actions::gpui_keystroke;
    assert_eq!(gpui_keystroke("Cmd+Shift+P"), "cmd-shift-p");
    assert_eq!(gpui_keystroke("Ctrl+Shift+1"), "ctrl-shift-1");
    assert_eq!(gpui_keystroke("Ctrl+Tab"), "ctrl-tab");
    assert_eq!(gpui_keystroke("Cmd+,"), "cmd-,");
    assert_eq!(gpui_keystroke("Cmd+Option+Shift+M"), "cmd-alt-shift-m");
}
