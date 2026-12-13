//! T018: versioned files (FR-035; contracts/settings-schema.md §Versioning).
#![allow(clippy::unwrap_used)]

use std::fs;

use rooty_settings::{LoadOutcome, Store, VersionedFile};
use toml::{Table, Value};

fn now() -> std::time::SystemTime {
    rooty_fsutil::time::parse_rfc3339("2026-12-11T10:15:00Z").unwrap()
}

fn no_upgrade(_: u32, _: &mut Table) {}

#[test]
fn missing_file_gives_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let mut f = VersionedFile::new(dir.path().join("settings.toml"), 2);
    let (t, outcome) = f.load(now(), no_upgrade);
    assert_eq!(t.len(), 0);
    assert_eq!(outcome, LoadOutcome::Missing);
}

#[test]
fn corrupt_file_is_renamed_and_defaults_used() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "this is = = not toml").unwrap();
    let mut f = VersionedFile::new(&path, 1);
    let (t, outcome) = f.load(now(), no_upgrade);
    assert_eq!(t.len(), 0);
    let kept = dir
        .path()
        .join("settings.toml.corrupt-2026-12-11T10-15-00Z");
    match outcome {
        LoadOutcome::Corrupt { kept: Some(k), .. } => assert_eq!(k, kept),
        other => panic!("{other:?}"),
    }
    assert!(!path.exists());
    assert_eq!(fs::read_to_string(kept).unwrap(), "this is = = not toml");
}

#[test]
fn bad_schema_version_is_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keymap.toml");
    for bad in [
        "schema_version = \"one\"",
        "schema_version = 0",
        "schema_version = -3",
    ] {
        fs::write(&path, bad).unwrap();
        let (_, outcome) = VersionedFile::new(&path, 1).load(now(), no_upgrade);
        assert!(
            matches!(outcome, LoadOutcome::Corrupt { .. }),
            "{bad}: {outcome:?}"
        );
        for e in fs::read_dir(dir.path()).unwrap() {
            fs::remove_file(e.unwrap().path()).unwrap();
        }
    }
}

#[test]
fn current_file_round_trips_without_schema_version_in_table() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "schema_version = 1\n[ui]\nwelcome_shown = true\n").unwrap();
    let mut f = VersionedFile::new(&path, 1);
    let (t, outcome) = f.load(now(), no_upgrade);
    assert_eq!(outcome, LoadOutcome::Current);
    assert!(!t.contains_key("schema_version"));
    f.save(&t).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("schema_version = 1"), "{text}");
}

#[test]
fn older_file_is_kept_upgraded_and_saved() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "schema_version = 1\nold = 1\n").unwrap();
    let mut f = VersionedFile::new(&path, 2);
    let (t, outcome) = f.load(now(), |from, t| {
        assert_eq!(from, 1);
        let v = t.remove("old").unwrap();
        t.insert("new".into(), v);
    });
    let kept = dir.path().join("settings.toml.pre-v1");
    assert_eq!(
        outcome,
        LoadOutcome::Upgraded {
            from: 1,
            kept: Some(kept.clone())
        }
    );
    assert_eq!(t.get("new"), Some(&Value::Integer(1)));
    assert_eq!(
        fs::read_to_string(kept).unwrap(),
        "schema_version = 1\nold = 1\n"
    );
    let saved = fs::read_to_string(&path).unwrap();
    assert!(
        saved.contains("schema_version = 2") && saved.contains("new = 1"),
        "{saved}"
    );
}

#[test]
fn newer_file_is_read_never_written_and_changes_go_to_own_version_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let newer = "schema_version = 3\nfuture = true\n[ui]\nwelcome_shown = true\n";
    fs::write(&path, newer).unwrap();
    let (mut store, outcome) = Store::open(VersionedFile::new(&path, 1), now(), no_upgrade);
    assert_eq!(outcome, LoadOutcome::Newer { found: 3 });
    assert!(store.table().contains_key("ui"));
    store.update(|t| {
        t.insert("mine".into(), Value::Boolean(true));
    });
    store.flush().unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        newer,
        "newer file untouched"
    );
    let own = dir.path().join("settings.v1.toml");
    assert!(fs::read_to_string(&own).unwrap().contains("mine = true"));

    // Next start of this version: its own file is used, the newer file still untouched.
    let (store, outcome) = Store::open(VersionedFile::new(&path, 1), now(), no_upgrade);
    assert_eq!(outcome, LoadOutcome::Newer { found: 3 });
    assert!(store.table().contains_key("mine"));

    // A version that supports schema 3 ignores the sibling.
    let (store, outcome) = Store::open(VersionedFile::new(&path, 3), now(), no_upgrade);
    assert_eq!(outcome, LoadOutcome::Current);
    assert!(!store.table().contains_key("mine"));
}

#[test]
fn failed_save_keeps_state_dirty_and_old_file_intact() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("config");
    fs::create_dir(&folder).unwrap();
    let path = folder.join("settings.toml");
    fs::write(&path, "schema_version = 1\nx = 1\n").unwrap();
    let (mut store, _) = Store::open(VersionedFile::new(&path, 1), now(), no_upgrade);
    store.update(|t| {
        t.insert("x".into(), Value::Integer(2));
    });
    // Folder removed during use (FR-035): put a file where the folder was.
    fs::remove_dir_all(&folder).unwrap();
    fs::write(&folder, "not a folder").unwrap();
    let err = store.flush().unwrap_err();
    assert_eq!(err.path, path);
    assert!(store.is_dirty());
    assert_eq!(store.table().get("x"), Some(&Value::Integer(2)));

    // The cause goes away: the retry succeeds and the store is clean.
    fs::remove_file(&folder).unwrap();
    store.flush().unwrap();
    assert!(!store.is_dirty());
    assert!(fs::read_to_string(&path).unwrap().contains("x = 2"));
}

#[cfg(unix)]
#[test]
fn failed_save_leaves_previous_file_unchanged() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    fs::write(&path, "schema_version = 1\nx = 1\n").unwrap();
    let (mut store, _) = Store::open(VersionedFile::new(&path, 1), now(), no_upgrade);
    store.update(|t| {
        t.insert("x".into(), Value::Integer(2));
    });
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let result = store.flush();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    if result.is_ok() {
        return; // running as root: folder permissions are not enforced
    }
    assert!(store.is_dirty());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "schema_version = 1\nx = 1\n"
    );
}

#[test]
fn an_oversized_file_is_set_aside_unread() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.toml");
    let big = vec![b'#'; usize::try_from(rooty_settings::versioned::MAX_FILE_BYTES).unwrap() + 1];
    fs::write(&path, big).unwrap();
    let mut f = VersionedFile::new(&path, 1);
    let (t, outcome) = f.load(now(), no_upgrade);
    assert_eq!(t.len(), 0);
    assert!(
        matches!(outcome, LoadOutcome::Corrupt { kept: Some(_), .. }),
        "{outcome:?}"
    );
    assert!(!path.exists());
}
