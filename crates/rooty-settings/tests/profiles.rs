//! T083: appearance profiles, per-host terminal choices, scrollback range and memory
//! estimate, and fallbacks when a profile or theme is deleted (FR-017e, FR-017g; SC-012).
#![allow(clippy::unwrap_used)]

use rooty_settings::profiles::{
    FALLBACK_THEME, ProfileError, clamp_scrollback, delete, host_prefs, profiles_using_theme,
    rename, resolve, save, scrollback_megabytes, set_clipboard, set_host_profile,
    set_paste_warning,
};
use rooty_settings::settings::{
    ClipboardWrite, CursorStyle, DEFAULT_NAME, PasteWarning, Profile, TerminalSettings,
};

fn big() -> Profile {
    Profile {
        font_size: 18,
        theme: "rooty-dusk".into(),
        cursor: CursorStyle::Bar,
        ..Profile::default()
    }
}

fn installed(id: &str) -> bool {
    id.starts_with("rooty-")
}

#[test]
fn hosts_use_their_profile_else_the_default() {
    let mut t = TerminalSettings::default();
    save(&mut t, "Big", big()).unwrap();
    set_host_profile(&mut t, "web1", Some("Big")).unwrap();
    assert_eq!(resolve(&t, "web1", &installed).name, "Big");
    assert_eq!(resolve(&t, "web1", &installed).profile.font_size, 18);
    assert_eq!(
        resolve(&t, "db1", &installed).name,
        DEFAULT_NAME,
        "no profile: default"
    );
    t.default_profile = "Big".into();
    assert_eq!(
        resolve(&t, "db1", &installed).name,
        "Big",
        "the chosen default"
    );
    assert_eq!(
        set_host_profile(&mut t, "web1", Some("Nope")),
        Err(ProfileError::Unknown)
    );
}

#[test]
fn deleting_a_profile_or_theme_falls_back() {
    let mut t = TerminalSettings::default();
    save(&mut t, "Big", big()).unwrap();
    set_host_profile(&mut t, "web1", Some("Big")).unwrap();
    set_host_profile(&mut t, "web2", Some("Big")).unwrap();
    t.default_profile = "Big".into();
    assert_eq!(delete(&mut t, "Big").unwrap(), ["web1", "web2"]);
    assert_eq!(t.default_profile, DEFAULT_NAME);
    assert_eq!(resolve(&t, "web1", &installed).name, DEFAULT_NAME);
    assert_eq!(delete(&mut t, DEFAULT_NAME), Err(ProfileError::IsDefault));

    save(
        &mut t,
        "Imported",
        Profile {
            theme: "imported:red-alert".into(),
            ..Profile::default()
        },
    )
    .unwrap();
    set_host_profile(&mut t, "web1", Some("Imported")).unwrap();
    assert_eq!(profiles_using_theme(&t, "imported:red-alert"), ["Imported"]);
    let r = resolve(&t, "web1", &installed);
    assert_eq!(
        (r.name.as_str(), r.profile.theme.as_str()),
        ("Imported", FALLBACK_THEME),
        "deleted theme falls back"
    );
    // A profile left dangling in the file (edited by hand) also falls back.
    t.hosts.get_mut("web1").unwrap().profile = Some("Gone".into());
    assert_eq!(resolve(&t, "web1", &installed).name, DEFAULT_NAME);
}

#[test]
fn names_are_checked_and_renames_follow() {
    let mut t = TerminalSettings::default();
    assert_eq!(save(&mut t, "", big()), Err(ProfileError::BadName));
    assert_eq!(
        save(&mut t, &"x".repeat(41), big()),
        Err(ProfileError::BadName)
    );
    assert_eq!(save(&mut t, " Big", big()), Err(ProfileError::BadName));
    assert_eq!(
        save(&mut t, "default", big()),
        Err(ProfileError::Taken),
        "names are unique ignoring case"
    );
    assert_eq!(
        save(
            &mut t,
            "Tiny",
            Profile {
                font_size: 5,
                ..Profile::default()
            }
        ),
        Err(ProfileError::BadFontSize)
    );
    save(&mut t, "Big", big()).unwrap();
    save(
        &mut t,
        "Big",
        Profile {
            font_size: 20,
            ..big()
        },
    )
    .unwrap();
    assert_eq!(
        t.profiles["Big"].font_size, 20,
        "saving an existing name updates it"
    );
    set_host_profile(&mut t, "web1", Some("Big")).unwrap();
    t.default_profile = "Big".into();
    rename(&mut t, "Big", "Large").unwrap();
    assert_eq!(host_prefs(&t, "web1").profile.as_deref(), Some("Large"));
    assert_eq!(t.default_profile, "Large");
    rename(&mut t, "Large", "large").unwrap();
    assert!(t.profiles.contains_key("large"), "case-only rename allowed");
    assert_eq!(
        rename(&mut t, DEFAULT_NAME, "Main"),
        Err(ProfileError::IsDefault)
    );
    assert_eq!(
        rename(&mut t, "large", DEFAULT_NAME),
        Err(ProfileError::Taken)
    );
}

#[test]
fn per_host_clipboard_and_paste_choices() {
    let mut t = TerminalSettings::default();
    assert_eq!(host_prefs(&t, "web1").clipboard_write, ClipboardWrite::Ask);
    assert_eq!(host_prefs(&t, "web1").paste_warning, PasteWarning::Warn);
    set_clipboard(&mut t, "web1", ClipboardWrite::Allow);
    set_paste_warning(&mut t, "web1", PasteWarning::Off);
    assert_eq!(
        host_prefs(&t, "web1").clipboard_write,
        ClipboardWrite::Allow
    );
    assert_eq!(host_prefs(&t, "web1").paste_warning, PasteWarning::Off);
    assert_eq!(
        host_prefs(&t, "web2").clipboard_write,
        ClipboardWrite::Ask,
        "per host"
    );
}

#[test]
fn scrollback_range_and_memory_estimate() {
    assert_eq!(clamp_scrollback(10), 1_000);
    assert_eq!(clamp_scrollback(5_000_000), 100_000);
    assert_eq!(clamp_scrollback(25_000), 25_000);
    let default = scrollback_megabytes(10_000);
    assert!(
        (15..=50).contains(&default),
        "default within SC-012's 50 MB per tab: {default} MB"
    );
    assert!(scrollback_megabytes(100_000) >= default * 9);
}
