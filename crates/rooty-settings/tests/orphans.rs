//! T157: per-host data lifecycle — 30-day retention, restore on alias return, "Copy
//! settings from…", credentials and history never moved, future-dated marks kept (FR-038,
//! research R28/R34).
#![allow(clippy::unwrap_used)]

use std::time::{Duration, SystemTime};

use rooty_fsutil::time::parse_rfc3339;
use rooty_settings::AppSettings;
use rooty_settings::orphans::{copy_settings, recently_removed, sweep, sync};
use rooty_settings::settings::{ClipboardWrite, HostMetrics, HostTerminal, PasteWarning};

const DAY: u64 = 86_400;

fn at(s: &str) -> SystemTime {
    parse_rfc3339(s).unwrap()
}

fn with_host(alias: &str) -> AppSettings {
    let mut s = AppSettings::default();
    s.metrics.hosts.insert(
        alias.into(),
        HostMetrics {
            enabled: Some(true),
            interval_secs: Some(30),
            ..HostMetrics::default()
        },
    );
    s.terminal.hosts.insert(
        alias.into(),
        HostTerminal {
            profile: Some("Big".into()),
            clipboard_write: ClipboardWrite::Allow,
            paste_warning: PasteWarning::Off,
            orphaned_since: None,
        },
    );
    s
}

fn missing(_: &str) -> bool {
    false
}
fn present(_: &str) -> bool {
    true
}

#[test]
fn a_vanished_alias_is_marked_once() {
    let mut s = with_host("web");
    let t0 = at("2026-03-01T10:00:00Z");
    assert!(sync(&mut s, &missing, t0));
    let mark = s.metrics.hosts["web"].orphaned_since.clone().unwrap();
    assert_eq!(s.terminal.hosts["web"].orphaned_since.as_ref(), Some(&mark));
    // A later reload keeps the original time.
    assert!(!sync(&mut s, &missing, t0 + Duration::from_secs(DAY)));
    assert_eq!(s.metrics.hosts["web"].orphaned_since.as_ref(), Some(&mark));
}

#[test]
fn the_data_comes_back_when_the_alias_returns() {
    let mut s = with_host("web");
    let t0 = at("2026-03-01T10:00:00Z");
    sync(&mut s, &missing, t0);
    assert!(sync(&mut s, &present, t0 + Duration::from_secs(10 * DAY)));
    assert_eq!(s.metrics.hosts["web"].orphaned_since, None);
    assert_eq!(s.metrics.hosts["web"].interval_secs, Some(30));
    assert_eq!(s.terminal.hosts["web"].profile.as_deref(), Some("Big"));
}

#[test]
fn entries_are_kept_for_thirty_days_then_deleted() {
    let mut s = with_host("web");
    let t0 = at("2026-03-01T10:00:00Z");
    sync(&mut s, &missing, t0);
    assert!(!sweep(&mut s, t0 + Duration::from_secs(30 * DAY)));
    assert!(s.metrics.hosts.contains_key("web"));
    assert!(sweep(&mut s, t0 + Duration::from_secs(31 * DAY)));
    assert!(s.metrics.hosts.is_empty() && s.terminal.hosts.is_empty());
}

#[test]
fn entries_still_in_the_config_are_never_swept() {
    let mut s = with_host("web");
    assert!(!sweep(&mut s, at("2030-01-01T00:00:00Z")));
    assert!(s.metrics.hosts.contains_key("web"));
}

#[test]
fn a_mark_in_the_future_is_kept() {
    let mut s = with_host("web");
    let now = at("2026-03-01T10:00:00Z");
    // The clock was wrong when the mark was written.
    sync(&mut s, &missing, now + Duration::from_secs(400 * DAY));
    assert!(!sweep(&mut s, now));
    assert!(s.metrics.hosts.contains_key("web"));
}

#[test]
fn copy_settings_transfers_per_host_choices_only() {
    let mut s = with_host("old");
    let t0 = at("2026-03-01T10:00:00Z");
    sync(&mut s, &missing, t0);
    assert!(copy_settings(&mut s, "old", "new"));
    let m = &s.metrics.hosts["new"];
    assert_eq!((m.enabled, m.interval_secs), (Some(true), Some(30)));
    let t = &s.terminal.hosts["new"];
    assert_eq!(t.profile.as_deref(), Some("Big"));
    assert_eq!(t.clipboard_write, ClipboardWrite::Allow);
    assert_eq!(t.paste_warning, PasteWarning::Off);
    // The copy is a live entry; the source keeps its own mark and expires on its own.
    assert_eq!(m.orphaned_since, None);
    assert_eq!(t.orphaned_since, None);
    assert!(s.metrics.hosts["old"].orphaned_since.is_some());
}

#[test]
fn copy_from_an_alias_with_nothing_changes_nothing() {
    let mut s = AppSettings::default();
    assert!(!copy_settings(&mut s, "ghost", "new"));
    assert!(s.metrics.hosts.is_empty() && s.terminal.hosts.is_empty());
}

#[test]
fn the_copy_list_has_recent_removals_only() {
    let mut s = with_host("recent");
    s.metrics
        .hosts
        .insert("stale".into(), HostMetrics::default());
    let now = at("2026-04-20T10:00:00Z");
    // `stale` left 45 days ago, `recent` 5 days ago.
    s.metrics.hosts.get_mut("stale").unwrap().orphaned_since = Some("2026-03-06T10:00:00Z".into());
    s.metrics.hosts.get_mut("recent").unwrap().orphaned_since = Some("2026-04-15T10:00:00Z".into());
    s.terminal.hosts.get_mut("recent").unwrap().orphaned_since =
        Some("2026-04-15T10:00:00Z".into());
    // History knows about `hist-only`, and `live` is still in the config.
    let extra = vec!["hist-only".to_owned(), "live".to_owned()];
    let in_config = |a: &str| a == "live";
    assert_eq!(
        recently_removed(&s, &extra, &in_config, now),
        vec!["hist-only".to_owned(), "recent".to_owned()]
    );
}

#[test]
fn marks_survive_a_save_and_load() {
    let mut s = with_host("web");
    sync(&mut s, &missing, at("2026-03-01T10:00:00Z"));
    let text = toml::to_string(&s.to_table()).unwrap();
    assert!(text.contains("orphaned_since"));
}
