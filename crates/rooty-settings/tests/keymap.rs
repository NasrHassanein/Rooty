//! Keymap rules, import/export and presets (contracts/keyboard-shortcuts.md; FR-010f).
#![allow(clippy::unwrap_used)]

use rooty_settings::keymap::{
    Keymap, KeymapError, Keystroke, Known, MUST_STAY_BOUND, Preset, validate,
};

const fn k(id: &'static str, macos: &'static str, other: &'static str) -> Known {
    Known {
        id,
        macos: Some(macos),
        other: Some(other),
    }
}

/// The default table of the contract (the app's own table is checked in its tests).
const KNOWN: &[Known] = &[
    k("host_switcher::Toggle", "Cmd+K", "Ctrl+Shift+K"),
    k("command_palette::Toggle", "Cmd+Shift+P", "Ctrl+Shift+P"),
    k("hosts::Focus", "Cmd+1", "Ctrl+Shift+1"),
    k("workspace::CycleFocus", "Cmd+Shift+E", "Ctrl+Shift+E"),
    k("hosts::Search", "Cmd+F", "Ctrl+Shift+F"),
    k("hosts::EditTags", "Cmd+Shift+T", "Ctrl+Shift+T"),
    k(
        "metrics::TogglePause",
        "Cmd+Option+Shift+M",
        "Ctrl+Shift+Alt+M",
    ),
    k("tabs::Next", "Ctrl+Tab", "Ctrl+Tab"),
    k("tabs::Prev", "Ctrl+Shift+Tab", "Ctrl+Shift+Tab"),
    k("tabs::Close", "Cmd+W", "Ctrl+Shift+W"),
    k("terminal::Copy", "Cmd+C", "Ctrl+Shift+C"),
    k("terminal::Paste", "Cmd+V", "Ctrl+Shift+V"),
    k("app::Quit", "Cmd+Q", "Ctrl+Shift+Q"),
    Known {
        id: "app::ShowWelcome",
        macos: None,
        other: None,
    },
];

fn eff(map: &Keymap, macos: bool, id: &str) -> Option<String> {
    map.effective(KNOWN, macos)
        .into_iter()
        .find(|(i, _)| i == id)
        .unwrap()
        .1
        .map(|s| s.text(macos))
}

#[test]
fn syntax_is_forgiving_about_case_and_names_and_strict_about_the_rest() {
    let s = Keystroke::parse("ctrl+SHIFT+k").unwrap();
    assert_eq!(s.text(false), "Ctrl+Shift+K");
    assert_eq!(
        Keystroke::parse("Cmd+Option+T").unwrap().text(true),
        "Cmd+Option+T"
    );
    assert_eq!(
        Keystroke::parse("Cmd+Option+T").unwrap().text(false),
        "Cmd+Alt+T"
    );
    assert_eq!(Keystroke::parse("Ctrl+Shift+pgdn").unwrap().key, "PageDown");
    assert_eq!(Keystroke::parse("Ctrl+Shift+f4").unwrap().key, "F4");
    assert_eq!(Keystroke::parse("Ctrl+Shift++").unwrap().key, "+");
    assert_eq!(Keystroke::parse("Ctrl+Shift+,").unwrap().key, ",");
    for bad in [
        "",
        "Ctrl+",
        "Ctrl+Shift",
        "Hyper+K",
        "Ctrl+Ctrl+K",
        "Ctrl+Shift+F99",
        "Ctrl+Shift+Foo",
        "Super+K",
    ] {
        assert!(Keystroke::parse(bad).is_none(), "{bad}");
    }
}

#[test]
fn every_default_is_valid_and_unique_per_platform() {
    for macos in [true, false] {
        for known in KNOWN {
            let text = if macos { known.macos } else { known.other };
            if let Some(text) = text {
                assert!(
                    validate(KNOWN, macos, known.id, text).is_ok(),
                    "{} {text}",
                    known.id
                );
            }
        }
        assert_eq!(Keymap::default().duplicates(KNOWN, macos).len(), 0);
    }
}

#[test]
fn plain_ctrl_is_refused_on_windows_and_linux_except_tab() {
    let mut map = Keymap::default();
    let err = map.set(KNOWN, false, "tabs::Close", "Ctrl+W").unwrap_err();
    assert_eq!(err, KeymapError::PlainCtrl("Ctrl+W".into()));
    assert_eq!(map, Keymap::default(), "nothing changed");
    assert!(
        map.set(KNOWN, false, "tabs::Close", "Ctrl+Shift+F4")
            .is_ok()
    );
    assert!(map.set(KNOWN, false, "tabs::Next", "Ctrl+Tab").is_ok());
    assert!(matches!(
        map.set(KNOWN, false, "tabs::Close", "Cmd+W"),
        Err(KeymapError::CmdOnOtherPlatform(_))
    ));
}

#[test]
fn macos_system_shortcuts_are_never_taken() {
    for text in [
        "Cmd+M",
        "Cmd+H",
        "Cmd+Tab",
        "Cmd+Space",
        "Cmd+Shift+4",
        "Cmd+Option+Esc",
    ] {
        assert!(
            matches!(
                validate(KNOWN, true, "tabs::Close", text),
                Err(KeymapError::MacosReserved(_))
            ),
            "{text}"
        );
    }
    assert!(validate(KNOWN, true, "tabs::Close", "Cmd+Shift+W").is_ok());
    assert!(matches!(
        validate(KNOWN, true, "tabs::Close", "W"),
        Err(KeymapError::MacosReserved(_))
    ));
}

#[test]
fn the_always_bound_actions_cannot_be_unbound() {
    assert_eq!(MUST_STAY_BOUND, ["workspace::CycleFocus", "hosts::Focus"]);
    for id in MUST_STAY_BOUND {
        for macos in [true, false] {
            assert_eq!(
                validate(KNOWN, macos, id, ""),
                Err(KeymapError::MustStayBound((*id).into()))
            );
        }
    }
    let mut map = Keymap::default();
    map.set(KNOWN, false, "tabs::Close", "").unwrap();
    assert_eq!(eff(&map, false, "tabs::Close"), None);
}

#[test]
fn unknown_actions_and_bad_syntax_are_refused() {
    assert_eq!(
        validate(KNOWN, false, "no::Such", "Ctrl+Shift+K"),
        Err(KeymapError::UnknownAction("no::Such".into()))
    );
    assert!(matches!(
        validate(KNOWN, false, "tabs::Close", "Ctrl+Shift+Banana"),
        Err(KeymapError::Syntax(_))
    ));
}

#[test]
fn a_duplicate_is_allowed_but_names_the_other_action() {
    let mut map = Keymap::default();
    let others = map
        .set(KNOWN, false, "tabs::Close", "Ctrl+Shift+K")
        .unwrap();
    assert_eq!(others, ["host_switcher::Toggle"]);
    assert_eq!(eff(&map, false, "tabs::Close").unwrap(), "Ctrl+Shift+K");
    let dups = map.duplicates(KNOWN, false);
    assert_eq!(dups.len(), 1);
    assert_eq!(dups[0].actions, ["host_switcher::Toggle", "tabs::Close"]);
    assert_eq!(
        map.set(KNOWN, false, "tabs::Close", "Ctrl+Shift+F4")
            .unwrap()
            .len(),
        0
    );
}

#[test]
fn resets_restore_the_defaults() {
    let mut map = Keymap::default();
    map.set(KNOWN, false, "tabs::Close", "Ctrl+Shift+F4")
        .unwrap();
    map.set(KNOWN, true, "tabs::Close", "Cmd+Shift+W").unwrap();
    map.set(KNOWN, false, "terminal::Copy", "Ctrl+Shift+Y")
        .unwrap();
    map.reset_action("tabs::Close");
    assert_eq!(eff(&map, false, "tabs::Close").unwrap(), "Ctrl+Shift+W");
    assert_eq!(eff(&map, false, "terminal::Copy").unwrap(), "Ctrl+Shift+Y");
    map.preset = Preset::Iterm2;
    map.reset_all();
    assert_eq!(map, Keymap::default());
}

#[test]
fn only_changes_are_stored_and_survive_a_save() {
    let mut map = Keymap::default();
    map.set(KNOWN, false, "tabs::Close", "Ctrl+Shift+F4")
        .unwrap();
    let table = map.to_table();
    let bindings = table["bindings"].as_table().unwrap();
    assert_eq!(bindings.len(), 1);
    assert_eq!(
        bindings["tabs::Close"]["other"].as_str(),
        Some("Ctrl+Shift+F4")
    );
    assert!(bindings["tabs::Close"].get("macos").is_none());
    let (back, skipped) = Keymap::from_table(KNOWN, &table);
    assert_eq!(back, map);
    assert_eq!(skipped.len(), 0);
}

#[test]
fn import_skips_what_breaks_a_rule_lists_it_and_applies_the_rest() {
    let text = r#"
schema_version = 1
preset = "gnome-terminal"

[bindings]
"tabs::Close" = { other = "Ctrl+Shift+F4" }
"terminal::Copy" = { other = "Ctrl+C", macos = "Cmd+Shift+C" }
"no::Such" = { other = "Ctrl+Shift+J" }
"workspace::CycleFocus" = { other = "" }
"app::Quit" = { macos = "Cmd+Q", other = "Ctrl+Shift+Banana" }
"#;
    let (map, skipped) = Keymap::import(KNOWN, text).unwrap();
    assert_eq!(map.preset, Preset::GnomeTerminal);
    assert_eq!(eff(&map, false, "tabs::Close").unwrap(), "Ctrl+Shift+F4");
    assert_eq!(eff(&map, true, "terminal::Copy").unwrap(), "Cmd+Shift+C");
    assert_eq!(
        eff(&map, false, "terminal::Copy").unwrap(),
        "Ctrl+Shift+C",
        "bad entry skipped"
    );
    assert_eq!(
        eff(&map, false, "workspace::CycleFocus").unwrap(),
        "Ctrl+Shift+E"
    );
    let reasons: Vec<(&str, Option<&str>, &str)> = skipped
        .iter()
        .map(|s| (s.action.as_str(), s.slot, s.reason.message_id()))
        .collect();
    assert_eq!(
        reasons,
        [
            ("app::Quit", Some("other"), "keymap-error-syntax"),
            ("no::Such", None, "keymap-error-unknown-action"),
            ("terminal::Copy", Some("other"), "keymap-error-plain-ctrl"),
            (
                "workspace::CycleFocus",
                Some("other"),
                "keymap-error-must-stay-bound"
            ),
        ]
    );
}

#[test]
fn text_that_is_not_toml_imports_nothing() {
    assert!(Keymap::import(KNOWN, "this is [not toml").is_err());
}

#[test]
fn export_then_import_gives_the_same_shortcuts() {
    let mut map = Keymap {
        preset: Preset::WindowsTerminal,
        ..Keymap::default()
    };
    map.set(KNOWN, false, "tabs::Close", "Ctrl+Shift+F4")
        .unwrap();
    map.set(KNOWN, true, "app::Quit", "").unwrap();
    let text = map.export(KNOWN);
    let (back, skipped) = Keymap::import(KNOWN, &text).unwrap();
    assert_eq!(skipped.len(), 0, "{skipped:?}");
    for macos in [true, false] {
        assert_eq!(back.effective(KNOWN, macos), map.effective(KNOWN, macos));
    }
}

#[test]
fn presets_change_only_their_rows() {
    let default = Keymap::default();
    let wt = Keymap {
        preset: Preset::WindowsTerminal,
        ..Keymap::default()
    };
    assert_eq!(
        eff(&wt, false, "host_switcher::Toggle").unwrap(),
        "Ctrl+Shift+T"
    );
    assert_eq!(
        eff(&wt, false, "hosts::EditTags").unwrap(),
        "Ctrl+Shift+Alt+T"
    );
    assert_eq!(eff(&wt, false, "tabs::Next").unwrap(), "Ctrl+Tab");
    assert_eq!(
        wt.duplicates(KNOWN, false).len(),
        0,
        "the preset moves EditTags out of the way"
    );
    // Rows not in the preset keep the default.
    for id in [
        "hosts::Focus",
        "workspace::CycleFocus",
        "metrics::TogglePause",
        "app::Quit",
    ] {
        for macos in [true, false] {
            assert_eq!(eff(&wt, macos, id), eff(&default, macos, id), "{id}");
        }
    }
    let gnome = Keymap {
        preset: Preset::GnomeTerminal,
        ..Keymap::default()
    };
    assert_eq!(
        eff(&gnome, false, "tabs::Next").unwrap(),
        "Ctrl+Shift+PageDown"
    );
    assert_eq!(
        eff(&gnome, false, "tabs::Prev").unwrap(),
        "Ctrl+Shift+PageUp"
    );
}

#[test]
fn presets_are_adapted_to_the_other_platform() {
    let iterm = Keymap {
        preset: Preset::Iterm2,
        ..Keymap::default()
    };
    assert_eq!(eff(&iterm, true, "host_switcher::Toggle").unwrap(), "Cmd+T");
    assert_eq!(eff(&iterm, true, "tabs::Next").unwrap(), "Cmd+Shift+]");
    assert_eq!(
        eff(&iterm, false, "host_switcher::Toggle").unwrap(),
        "Ctrl+Shift+T"
    );
    assert_eq!(
        eff(&iterm, false, "hosts::EditTags").unwrap(),
        "Ctrl+Shift+Alt+T"
    );
    assert_eq!(
        eff(&iterm, false, "command_palette::Toggle").unwrap(),
        "Ctrl+Shift+O"
    );
    let wt = Keymap {
        preset: Preset::WindowsTerminal,
        ..Keymap::default()
    };
    assert_eq!(eff(&wt, true, "host_switcher::Toggle").unwrap(), "Cmd+T");
    assert_eq!(eff(&wt, true, "hosts::EditTags").unwrap(), "Cmd+Option+T");
    assert_eq!(
        eff(&wt, true, "tabs::Prev").unwrap(),
        "Ctrl+Shift+Tab",
        "never Cmd+Tab"
    );
    for p in Preset::ALL {
        let map = Keymap {
            preset: p,
            ..Keymap::default()
        };
        for macos in [true, false] {
            for (id, stroke) in map.effective(KNOWN, macos) {
                if let Some(s) = stroke {
                    assert!(
                        validate(KNOWN, macos, &id, &s.text(macos)).is_ok(),
                        "{p:?} {id} {s}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_user_override_beats_the_preset() {
    let mut map = Keymap {
        preset: Preset::GnomeTerminal,
        ..Keymap::default()
    };
    map.set(KNOWN, false, "tabs::Next", "Ctrl+Shift+Right")
        .unwrap();
    assert_eq!(eff(&map, false, "tabs::Next").unwrap(), "Ctrl+Shift+Right");
    assert_eq!(eff(&map, false, "tabs::Prev").unwrap(), "Ctrl+Shift+PageUp");
}
