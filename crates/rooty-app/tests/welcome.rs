//! T054 (welcome part): shown once and reopenable, crash reporting off unless chosen,
//! `AppImage`-only link opt-in unchecked by default (FR-031, FR-032, FR-033a).
#![allow(clippy::unwrap_used)]

use rooty_app::i18n::I18n;
use rooty_app::welcome::{ConfigLine, TIPS, Welcome, show_at_start};
use rooty_settings::AppSettings;
use rooty_settings::settings::CrashReports;

fn found() -> ConfigLine {
    ConfigLine::Found("~/.ssh/config".into())
}

#[test]
fn shown_once_then_only_on_request() {
    let mut prefs = AppSettings::default();
    assert!(show_at_start(&prefs));
    Welcome::mark_shown(&mut prefs);
    assert!(!show_at_start(&prefs), "not again at the next start");
    // Reopening from the Help menu builds the panel from the stored choices.
    prefs.crash_reports = CrashReports::On;
    assert!(Welcome::new(&prefs, found(), false, false).crash_reports);
}

#[test]
fn crash_reporting_is_off_unless_chosen() {
    let mut prefs = AppSettings::default();
    let w = Welcome::new(&prefs, found(), false, false);
    assert!(!w.crash_reports, "off preselected");
    w.dismiss(&mut prefs);
    assert_eq!(
        prefs.crash_reports,
        CrashReports::Off,
        "dismissing without choosing leaves it off"
    );
    assert!(prefs.welcome_shown);

    let mut prefs = AppSettings::default();
    let mut w = Welcome::new(&prefs, found(), false, false);
    w.set_crash_reports(true, &mut prefs);
    w.dismiss(&mut prefs);
    assert_eq!(prefs.crash_reports, CrashReports::On);
}

#[test]
fn link_opt_in_only_in_the_appimage_and_unchecked() {
    let mut prefs = AppSettings::default();
    let mut packaged = Welcome::new(&prefs, found(), false, false);
    assert_eq!(packaged.link_handler, None, "packages register at install");
    assert!(!packaged.set_link_handler(true, &mut prefs));
    assert!(!prefs.link_handler);

    let mut appimage = Welcome::new(&prefs, found(), true, false);
    assert_eq!(appimage.link_handler, Some(false), "unchecked by default");
    assert!(
        appimage.set_link_handler(true, &mut prefs),
        "registration must change"
    );
    assert!(prefs.link_handler);
    assert!(!appimage.set_link_handler(true, &mut prefs), "no change");
    // A stored opt-in whose registration has gone (e.g. the AppImage moved) shows unchecked.
    assert_eq!(
        Welcome::new(&prefs, found(), true, false).link_handler,
        Some(false)
    );
    assert_eq!(
        Welcome::new(&prefs, found(), true, true).link_handler,
        Some(true)
    );
}

#[test]
fn config_line_and_tips_are_translated() {
    let w = Welcome::new(
        &AppSettings::default(),
        ConfigLine::Missing("~/.ssh/config".into()),
        false,
        false,
    );
    assert_eq!(w.config, ConfigLine::Missing("~/.ssh/config".into()));
    let i18n = I18n::new(Some("en-US")).unwrap();
    for id in TIPS.iter().chain(&[
        "welcome-title",
        "welcome-config-found",
        "welcome-config-missing",
        "welcome-crash-reports",
        "welcome-crash-reports-detail",
        "welcome-link-handler",
        "welcome-close",
    ]) {
        assert!(i18n.has(id), "{id}");
    }
}
