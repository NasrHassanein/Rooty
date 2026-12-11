//! T027: appearance modes, accent palette contrast, high contrast, re-theme on OS change
//! (FR-010b, FR-010e).

use rooty_app::theme::{
    OsAppearance, PALETTE, Rgb, TEXT_CONTRAST, ThemeController, Tokens, UI_CONTRAST, contrast,
    ensure_contrast, resolve,
};
use rooty_settings::settings::AppearanceMode;

const LIGHT_OS: OsAppearance = OsAppearance {
    dark: false,
    high_contrast: false,
    accent: None,
};
const DARK_OS: OsAppearance = OsAppearance {
    dark: true,
    high_contrast: false,
    accent: None,
};

fn check_tokens(t: &Tokens, label: &str) {
    for bg in [t.background, t.surface] {
        for (name, fg) in [
            ("text", t.text),
            ("muted", t.text_muted),
            ("accent", t.accent),
        ] {
            let c = contrast(fg, bg);
            assert!(c >= TEXT_CONTRAST, "{label}: {name} {c:.2} on {bg:?}");
        }
        for (name, ui) in [
            ("border", t.border),
            ("focus", t.focus_ring),
            ("ok", t.status.ok),
            ("warning", t.status.warning),
            ("error", t.status.error),
            ("key", t.status.key_changed),
        ] {
            let c = contrast(ui, bg);
            assert!(c >= UI_CONTRAST, "{label}: {name} {c:.2} on {bg:?}");
        }
    }
    let on = contrast(t.on_accent, t.accent);
    assert!(on >= TEXT_CONTRAST, "{label}: text on accent {on:.2}");
}

#[test]
fn contrast_ratio_matches_wcag_examples() {
    let white = Rgb(255, 255, 255);
    let black = Rgb(0, 0, 0);
    assert!((contrast(white, black) - 21.0).abs() < 1e-9);
    assert!((contrast(white, white) - 1.0).abs() < 1e-9);
    assert!((contrast(Rgb::hex("#767676").unwrap(), white) - 4.54).abs() < 0.01);
    assert_eq!(Rgb::hex("#0b5cd5"), Some(Rgb(0x0b, 0x5c, 0xd5)));
    assert_eq!(Rgb::hex("0b5cd5"), None);
    assert_eq!(Rgb::hex("#zzzzzz"), None);
}

#[test]
fn every_palette_color_meets_contrast_in_both_modes() {
    assert!(PALETTE.len() >= 6);
    for a in PALETTE {
        for (mode, os) in [
            (AppearanceMode::Light, LIGHT_OS),
            (AppearanceMode::Dark, DARK_OS),
        ] {
            let t = resolve(mode, a.id, os);
            check_tokens(&t, &format!("{} {mode:?}", a.id));
        }
    }
}

#[test]
fn system_mode_follows_the_os_and_settings_can_force_a_mode() {
    assert!(!resolve(AppearanceMode::System, "blue", LIGHT_OS).dark);
    assert!(resolve(AppearanceMode::System, "blue", DARK_OS).dark);
    assert!(resolve(AppearanceMode::Dark, "blue", LIGHT_OS).dark);
    assert!(!resolve(AppearanceMode::Light, "blue", DARK_OS).dark);
}

#[test]
fn system_accent_uses_the_os_color_adjusted_for_contrast() {
    let pale = OsAppearance {
        accent: Some(Rgb(0xff, 0xe0, 0x80)),
        ..LIGHT_OS
    };
    let t = resolve(AppearanceMode::System, "system", pale);
    check_tokens(&t, "pale OS accent on light");
    let darkish = OsAppearance {
        accent: Some(Rgb(0x10, 0x20, 0x60)),
        ..DARK_OS
    };
    let t = resolve(AppearanceMode::System, "system", darkish);
    check_tokens(&t, "dark OS accent on dark");
    // No OS accent: the default palette color.
    let t = resolve(AppearanceMode::System, "system", LIGHT_OS);
    assert_eq!(t.accent, PALETTE[0].light);
    // A color that already passes is kept.
    let good = Rgb(0x0b, 0x5c, 0xd5);
    assert_eq!(
        ensure_contrast(good, &[Rgb(255, 255, 255)], TEXT_CONTRAST),
        good
    );
}

#[test]
fn high_contrast_takes_precedence_over_mode_and_accent() {
    for dark in [false, true] {
        let os = OsAppearance {
            dark,
            high_contrast: true,
            accent: Some(Rgb(1, 2, 3)),
        };
        for mode in AppearanceMode::ALL {
            let t = resolve(*mode, "pink", os);
            assert!(t.high_contrast);
            assert_eq!(
                t.dark, dark,
                "high contrast follows the OS, not the forced mode"
            );
            check_tokens(&t, &format!("high contrast dark={dark}"));
            assert!(
                contrast(t.text, t.background) >= 7.0,
                "enhanced text contrast"
            );
        }
    }
}

#[test]
fn status_colors_do_not_depend_on_the_accent() {
    for os in [LIGHT_OS, DARK_OS] {
        let first = resolve(AppearanceMode::System, PALETTE[0].id, os).status;
        for a in PALETTE {
            assert_eq!(
                resolve(AppearanceMode::System, a.id, os).status,
                first,
                "{}",
                a.id
            );
        }
        let with_os_accent = OsAppearance {
            accent: Some(Rgb(200, 0, 0)),
            ..os
        };
        assert_eq!(
            resolve(AppearanceMode::System, "system", with_os_accent).status,
            first
        );
    }
}

#[test]
fn unknown_accent_id_falls_back_to_default() {
    assert_eq!(
        resolve(AppearanceMode::Light, "chartreuse", LIGHT_OS).accent,
        PALETTE[0].light
    );
}

/// A fake OS appearance source: the test flips it and checks that the controller's tokens
/// change in the same call, i.e. before the next frame.
#[test]
fn os_change_retheme_is_immediate() {
    let mut c = ThemeController::new(AppearanceMode::System, "green", LIGHT_OS);
    assert!(!c.tokens().dark);
    assert!(c.os_changed(DARK_OS));
    assert!(c.tokens().dark);
    assert_eq!(
        c.tokens().accent,
        PALETTE.iter().find(|a| a.id == "green").unwrap().dark
    );
    assert!(!c.os_changed(DARK_OS), "no change, no redraw");
    assert!(c.os_changed(OsAppearance {
        high_contrast: true,
        ..DARK_OS
    }));
    assert!(c.tokens().high_contrast);
    // A forced mode ignores OS dark-mode changes.
    let mut forced = ThemeController::new(AppearanceMode::Light, "blue", LIGHT_OS);
    assert!(!forced.os_changed(DARK_OS));
    assert!(forced.settings_changed(AppearanceMode::Dark, "blue"));
    assert!(forced.tokens().dark);
}
