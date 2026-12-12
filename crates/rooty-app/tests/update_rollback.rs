//! Start-failure detection and rollback, and who may update at all (FR-028a, FR-028b;
//! research R30).
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant, SystemTime};

use rooty_app::update_guard::{
    MAX_FAILED_STARTS, Start, WATCHDOG, Watchdog, begin, guard_start, open_store, restore_file,
    succeeded, user_quit_during_start, watchdog_fired,
};
use rooty_app::updater::UpdaterState;
use rooty_settings::{AdminPolicy, InstallKind, UpdatesState};

fn updated() -> UpdaterState {
    UpdaterState {
        previous_version: Some("1.1.0".into()),
        staged_version: Some("1.2.0".into()),
        ..UpdaterState::default()
    }
}

#[test]
fn a_start_that_succeeds_clears_the_count_and_frees_the_old_version() {
    let mut s = updated();
    assert_eq!(begin(&mut s, "1.2.0"), Start::Launch);
    assert_eq!(s.failed_starts, 1);
    assert_eq!(succeeded(&mut s).as_deref(), Some("1.1.0"));
    assert_eq!(s.failed_starts, 0);
    assert_eq!(s.previous_version, None);
    assert_eq!(s.staged_version, None);
}

#[test]
fn two_failed_starts_in_a_row_roll_back_on_the_next_start() {
    let mut s = updated();
    assert_eq!(begin(&mut s, "1.2.0"), Start::Launch); // crashed
    assert_eq!(begin(&mut s, "1.2.0"), Start::Launch); // crashed again
    assert_eq!(s.failed_starts, MAX_FAILED_STARTS);
    let third = begin(&mut s, "1.2.0");
    assert_eq!(
        third,
        Start::Rollback {
            restore: "1.1.0".into(),
            skipped: "1.2.0".into()
        }
    );
    assert_eq!(s.skipped_versions, ["1.2.0"]);
    assert_eq!(s.failed_starts, 0);
    assert_eq!(s.previous_version, None);
    assert_eq!(s.staged_version, None);
}

#[test]
fn one_failure_followed_by_a_success_is_forgiven() {
    let mut s = updated();
    begin(&mut s, "1.2.0"); // crashed
    begin(&mut s, "1.2.0"); // starts fine this time
    succeeded(&mut s);
    assert_eq!(begin(&mut s, "1.2.0"), Start::Launch);
    assert_eq!(
        s.failed_starts, 0,
        "only the first starts of an update are counted"
    );
}

#[test]
fn quitting_while_starting_is_not_a_failure() {
    let mut s = updated();
    begin(&mut s, "1.2.0");
    user_quit_during_start(&mut s);
    assert_eq!(s.failed_starts, 0);
    user_quit_during_start(&mut s);
    assert_eq!(s.failed_starts, 0, "never below zero");
    for _ in 0..5 {
        begin(&mut s, "1.2.0");
        user_quit_during_start(&mut s);
    }
    assert_eq!(
        begin(&mut s, "1.2.0"),
        Start::Launch,
        "five quits never roll back"
    );
}

#[test]
fn a_start_that_hangs_stays_counted_and_the_second_one_rolls_back_at_once() {
    let mut s = updated();
    begin(&mut s, "1.2.0");
    assert_eq!(
        watchdog_fired(&mut s, "1.2.0"),
        None,
        "the first failure only counts"
    );
    assert_eq!(s.failed_starts, 1);
    begin(&mut s, "1.2.0");
    let r = watchdog_fired(&mut s, "1.2.0");
    assert_eq!(
        r,
        Some(Start::Rollback {
            restore: "1.1.0".into(),
            skipped: "1.2.0".into()
        })
    );
}

#[test]
fn the_watchdog_runs_out_after_sixty_seconds_unless_the_start_succeeded() {
    let t0 = Instant::now();
    let mut w = Watchdog::new(t0);
    assert!(!w.is_overdue(t0 + Duration::from_secs(59)));
    assert!(w.is_overdue(t0 + WATCHDOG));
    assert_eq!(WATCHDOG, Duration::from_secs(60));
    w.disarm();
    assert!(!w.is_overdue(t0 + Duration::from_secs(600)));
}

#[test]
fn a_normal_start_without_an_update_is_never_counted_or_blocked() {
    let mut s = UpdaterState::default();
    for _ in 0..5 {
        assert_eq!(begin(&mut s, "1.0.0"), Start::Launch);
    }
    assert_eq!(s.failed_starts, 0);
    // A stale count with nothing to go back to does not block starting.
    s.failed_starts = 2;
    assert_eq!(begin(&mut s, "1.0.0"), Start::Launch);
    assert_eq!(s.failed_starts, 0);
}

#[test]
fn the_count_is_on_disk_before_the_ui_starts() {
    let dir = tempfile::tempdir().unwrap();
    let now = SystemTime::now();
    let mut store = open_store(dir.path(), now);
    store.update(|t| *t = updated().to_table());
    store.flush().unwrap();
    for expected in [1, 2] {
        let (start, saved) = guard_start(dir.path(), "1.2.0", now);
        assert_eq!(start, Start::Launch);
        saved.unwrap();
        let on_disk = UpdaterState::from_table(open_store(dir.path(), now).table());
        assert_eq!(on_disk.failed_starts, expected);
    }
    let (start, saved) = guard_start(dir.path(), "1.2.0", now);
    saved.unwrap();
    assert!(matches!(start, Start::Rollback { .. }));
    let on_disk = UpdaterState::from_table(open_store(dir.path(), now).table());
    assert_eq!(on_disk.skipped_versions, ["1.2.0"]);
}

#[test]
fn the_previous_file_goes_back_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let (previous, current) = (
        dir.path().join("old.AppImage"),
        dir.path().join("Rooty.AppImage"),
    );
    std::fs::write(&previous, "old").unwrap();
    std::fs::write(&current, "new").unwrap();
    restore_file(&previous, &current).unwrap();
    assert_eq!(std::fs::read_to_string(&current).unwrap(), "old");
    assert!(!previous.exists());
}

#[test]
fn updates_follow_the_install_kind_then_the_administrator_then_the_user() {
    let admin = AdminPolicy {
        updates_disabled: true,
    };
    let none = AdminPolicy::default();
    assert_eq!(
        UpdatesState::resolve(true, none, InstallKind::Standalone),
        UpdatesState::On
    );
    assert_eq!(
        UpdatesState::resolve(false, none, InstallKind::Standalone),
        UpdatesState::OffByUser
    );
    assert_eq!(
        UpdatesState::resolve(true, admin, InstallKind::Standalone),
        UpdatesState::ManagedByAdministrator
    );
    assert_eq!(
        UpdatesState::resolve(true, admin, InstallKind::PackageManager),
        UpdatesState::FromPackageManager
    );
    assert_eq!(
        UpdatesState::resolve(true, none, InstallKind::Flatpak),
        UpdatesState::FromFlathub
    );
    for s in [
        UpdatesState::OffByUser,
        UpdatesState::ManagedByAdministrator,
        UpdatesState::FromPackageManager,
        UpdatesState::FromFlathub,
    ] {
        assert!(!s.checks_for_updates(), "{s:?}");
    }
    assert!(UpdatesState::On.user_can_change() && UpdatesState::OffByUser.user_can_change());
    assert!(!UpdatesState::ManagedByAdministrator.user_can_change());
}
