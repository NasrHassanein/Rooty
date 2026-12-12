//! The Windows launcher: version switch, start counter, rollback to the previous folder
//! (FR-028a; research R13).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;

use rooty_launcher::{Action, Layout, app_exe, app_folder, load, mark_success, prepare, save};

fn install(root: &Path, versions: &[&str]) {
    for v in versions {
        fs::create_dir_all(app_folder(root, v)).unwrap();
        fs::write(app_exe(root, v), v).unwrap();
    }
}

fn after_update() -> Layout {
    Layout {
        current: "1.2.0".into(),
        previous: Some("1.1.0".into()),
        ..Layout::default()
    }
}

#[test]
fn the_file_round_trips_and_bad_text_gives_an_empty_layout() {
    let l = Layout {
        failed_starts: 1,
        skipped: vec!["1.0.5".into()],
        ..after_update()
    };
    assert_eq!(Layout::parse(&l.render()), l);
    assert_eq!(Layout::parse("this is [not toml"), Layout::default());
    assert_eq!(
        Layout::parse("current = \"1.0.0\"\nfailed_starts = 99").failed_starts,
        2
    );
}

#[test]
fn a_new_version_becomes_current_and_the_old_one_is_kept() {
    let mut l = Layout {
        current: "1.1.0".into(),
        ..Layout::default()
    };
    l.switch_to("1.2.0");
    assert_eq!(
        (l.current.as_str(), l.previous.as_deref()),
        ("1.2.0", Some("1.1.0"))
    );
    assert_eq!(l.failed_starts, 0);
}

#[test]
fn two_failed_starts_switch_back_to_the_previous_folder() {
    let mut l = after_update();
    assert_eq!(l.begin_start(), Action::Run("1.2.0".into()));
    assert_eq!(l.begin_start(), Action::Run("1.2.0".into()));
    assert_eq!(
        l.begin_start(),
        Action::RolledBack {
            restored: "1.1.0".into(),
            skipped: "1.2.0".into()
        }
    );
    assert_eq!(l.current, "1.1.0");
    assert_eq!(l.previous, None);
    assert_eq!(l.skipped, ["1.2.0"]);
    assert_eq!(l.failed_starts, 0);
    assert_eq!(
        l.begin_start(),
        Action::Run("1.1.0".into()),
        "and it stays there"
    );
}

#[test]
fn a_success_clears_the_count_and_frees_the_old_version() {
    let mut l = after_update();
    l.begin_start();
    assert_eq!(l.succeeded().as_deref(), Some("1.1.0"));
    assert_eq!((l.failed_starts, l.previous), (0, None));
}

#[test]
fn quitting_during_start_is_not_a_failure() {
    let mut l = after_update();
    for _ in 0..4 {
        l.begin_start();
        l.user_quit();
    }
    assert_eq!(l.begin_start(), Action::Run("1.2.0".into()));
}

#[test]
fn without_an_update_nothing_is_counted() {
    let mut l = Layout {
        current: "1.0.0".into(),
        failed_starts: 2,
        ..Layout::default()
    };
    assert_eq!(l.begin_start(), Action::Run("1.0.0".into()));
    assert_eq!(l.failed_starts, 0);
}

#[test]
fn the_count_is_saved_before_the_app_starts_and_the_exe_is_the_current_folders() {
    let dir = tempfile::tempdir().unwrap();
    install(dir.path(), &["1.1.0", "1.2.0"]);
    save(dir.path(), &after_update()).unwrap();
    let (action, exe) = prepare(dir.path()).unwrap();
    assert_eq!(action, Action::Run("1.2.0".into()));
    assert_eq!(exe, app_exe(dir.path(), "1.2.0"));
    assert_eq!(load(dir.path()).unwrap().failed_starts, 1);
}

#[test]
fn the_launcher_rolls_back_for_real_and_removes_the_failed_folder() {
    let dir = tempfile::tempdir().unwrap();
    install(dir.path(), &["1.1.0", "1.2.0"]);
    save(dir.path(), &after_update()).unwrap();
    prepare(dir.path()).unwrap();
    prepare(dir.path()).unwrap();
    let (action, exe) = prepare(dir.path()).unwrap();
    assert!(matches!(action, Action::RolledBack { .. }));
    assert_eq!(exe, app_exe(dir.path(), "1.1.0"));
    assert!(!app_folder(dir.path(), "1.2.0").exists());
    let saved = load(dir.path()).unwrap();
    assert_eq!(
        (saved.current.as_str(), saved.skipped),
        ("1.1.0", vec!["1.2.0".to_owned()])
    );
}

#[test]
fn the_app_reports_success_and_the_old_folder_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    install(dir.path(), &["1.1.0", "1.2.0"]);
    save(dir.path(), &after_update()).unwrap();
    prepare(dir.path()).unwrap();
    mark_success(dir.path()).unwrap();
    assert!(!app_folder(dir.path(), "1.1.0").exists());
    assert!(app_folder(dir.path(), "1.2.0").exists());
    let saved = load(dir.path()).unwrap();
    assert_eq!((saved.failed_starts, saved.previous), (0, None));
    mark_success(dir.path()).unwrap(); // nothing left to do
}

#[test]
fn a_missing_layout_or_folder_is_an_error_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    assert!(prepare(dir.path()).is_err());
    save(
        dir.path(),
        &Layout {
            current: "1.0.0".into(),
            ..Layout::default()
        },
    )
    .unwrap();
    assert!(prepare(dir.path()).is_err(), "no app-1.0.0 folder");
}
