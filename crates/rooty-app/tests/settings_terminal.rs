//! Terminal settings page model (FR-010d, FR-017e, FR-017g).
#![allow(clippy::unwrap_used)]

use std::path::Path;

use rooty_app::i18n::I18n;
use rooty_app::settings_terminal::{
    clipboard_choices, create_profile, cursor_choices, delete_profile, font_sizes, host_choices,
    import_theme, paste_choices, profile_names, set_announce_output, set_scrollback,
};
use rooty_settings::profiles;
use rooty_settings::settings::{ClipboardWrite, PasteWarning, Profile, TerminalSettings};
use rooty_settings::themes::library;

fn en() -> I18n {
    I18n::new(Some("en-US")).unwrap()
}

#[test]
fn font_and_cursor_choices() {
    let i = en();
    assert_eq!(font_sizes(), 6..=72);
    let labels: Vec<String> = cursor_choices(&i).into_iter().map(|(_, l)| l).collect();
    assert_eq!(labels, ["Block", "Bar", "Underline"]);
    assert_eq!(clipboard_choices(&i).len(), 3);
    assert_eq!(paste_choices(&i)[1].1, "Don't warn");
}

#[test]
fn scrollback_is_clamped_and_shows_memory() {
    let i = en();
    let mut t = TerminalSettings::default();
    assert_eq!(set_scrollback(&mut t, 10, &i).0, 1000);
    assert_eq!(set_scrollback(&mut t, 10_000_000, &i).0, 100_000);
    let (lines, estimate) = set_scrollback(&mut t, 10_000, &i);
    assert_eq!((lines, t.scrollback_lines), (10_000, 10_000));
    assert_eq!(
        estimate, "about 20 MB per tab",
        "10,000 rows × 1,952 bytes, rounded"
    );
}

#[test]
fn theme_import_errors_are_shown_in_words() {
    let i = en();
    let dir = tempfile::tempdir().unwrap();
    let lib = library(dir.path(), std::time::SystemTime::now());
    let bad = dir.path().join("x.txt");
    std::fs::write(&bad, "nothing").unwrap();
    let e = import_theme(dir.path(), &bad, &lib, &i).unwrap_err();
    assert!(e.contains(".itermcolors"), "{e}");
    let missing = dir.path().join("gone.itermcolors");
    assert!(import_theme(dir.path(), &missing, &lib, &i).is_err());
    let good = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rooty-settings/tests/fixtures/themes/Red Alert.itermcolors");
    let added = import_theme(dir.path(), &good, &lib, &i).unwrap();
    assert_eq!(added.len(), 1);
    assert!(
        library(dir.path(), std::time::SystemTime::now())
            .get(&added[0].id)
            .is_some()
    );
}

#[test]
fn profiles_are_created_and_deleted_with_feedback() {
    let i = en();
    let mut t = TerminalSettings::default();
    create_profile(&mut t, "Production", Profile::default(), &i).unwrap();
    assert_eq!(
        create_profile(&mut t, "Production", Profile::default(), &i).unwrap_err(),
        "Another profile already has this name."
    );
    let big = Profile {
        font_size: 99,
        ..Profile::default()
    };
    assert!(
        create_profile(&mut t, "Big", big, &i)
            .unwrap_err()
            .contains("6 and 72")
    );
    assert_eq!(profile_names(&t), ["Default", "Production"]);
    profiles::set_host_profile(&mut t, "web1", Some("Production")).unwrap();
    assert_eq!(
        delete_profile(&mut t, "Production", &i).unwrap(),
        "The host web1 now uses the Default profile."
    );
    assert!(delete_profile(&mut t, "Default", &i).is_err());
}

#[test]
fn announcements_and_per_host_choices() {
    let mut t = TerminalSettings::default();
    set_announce_output(&mut t, true);
    assert!(t.announce_output);
    profiles::set_clipboard(&mut t, "web1", ClipboardWrite::Allow);
    profiles::set_paste_warning(&mut t, "gone", PasteWarning::Off);
    profiles::set_clipboard(&mut t, "plain", ClipboardWrite::Ask);
    let rows = host_choices(&t, &|h| h != "gone");
    let shown: Vec<(&str, bool)> = rows.iter().map(|r| (r.host.as_str(), r.orphaned)).collect();
    assert_eq!(
        shown,
        [("gone", true), ("web1", false)],
        "hosts with only defaults are not listed"
    );
}
