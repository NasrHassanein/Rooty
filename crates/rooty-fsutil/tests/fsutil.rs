//! T017: atomic write, link resolution, backups and rotation (FR-007, FR-007a, FR-007b).
#![allow(clippy::unwrap_used)] // test helpers, not only #[test] functions

use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rooty_fsutil::backup::utc_stamp;
use rooty_fsutil::{
    BACKUP_DIR_NAME, BackupStore, FsError, KEEP_PER_FILE, hash_bytes, hash_file, write_atomic,
    write_with_backup,
};

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn setup() -> (tempfile::TempDir, std::path::PathBuf, BackupStore) {
    let tmp = tempfile::tempdir().unwrap();
    let ssh = tmp.path().join(".ssh");
    fs::create_dir(&ssh).unwrap();
    let config = ssh.join("config");
    fs::write(&config, "Host a\n  HostName a.example\n").unwrap();
    let store = BackupStore::new(&ssh);
    (tmp, config, store)
}

#[test]
fn atomic_write_replaces_content_and_leaves_no_temp_files() {
    let (_tmp, config, _) = setup();
    write_atomic(&config, b"Host b\n").unwrap();
    assert_eq!(fs::read(&config).unwrap(), b"Host b\n");
    let names: Vec<_> = fs::read_dir(config.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("config")]);
}

#[test]
fn atomic_write_creates_missing_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("new");
    write_atomic(&path, b"x").unwrap();
    assert_eq!(fs::read(path).unwrap(), b"x");
}

#[test]
fn utc_stamp_is_fixed_width_utc() {
    assert_eq!(utc_stamp(at(0)), "19700101T000000.000Z");
    // 2026-12-11 10:15:00.123 UTC
    let t = at(1_796_984_100) + Duration::from_millis(123);
    assert_eq!(utc_stamp(t), "20261211T101500.123Z");
    assert_eq!(utc_stamp(at(951_782_400)), "20000229T000000.000Z");
}

#[test]
fn backup_name_identifies_file_and_time_and_folder_is_hidden() {
    let (_tmp, config, store) = setup();
    let backup = store.create(&config, at(1_796_984_100)).unwrap();
    assert_eq!(backup.parent().unwrap(), store.dir());
    assert!(store.dir().ends_with(BACKUP_DIR_NAME));
    let name = backup.file_name().unwrap().to_str().unwrap();
    let parts: Vec<_> = name.splitn(3, '.').collect();
    assert_eq!(parts[0], "config");
    assert_eq!(parts[1].len(), 8, "short path id: {name}");
    assert_eq!(parts[2], "20261211T101500.000Z");
    assert_eq!(fs::read(&backup).unwrap(), fs::read(&config).unwrap());
    assert!(store.contains(&backup));
    assert!(!store.contains(&config));
}

#[test]
fn same_name_in_different_folders_gets_separate_histories() {
    let (tmp, config, store) = setup();
    let other_dir = tmp.path().join(".ssh/conf.d");
    fs::create_dir(&other_dir).unwrap();
    let other = other_dir.join("config");
    fs::write(&other, "Host other\n").unwrap();
    store.create(&config, at(10)).unwrap();
    store.create(&other, at(10)).unwrap();
    assert_eq!(store.list(&config).unwrap().len(), 1);
    assert_eq!(store.list(&other).unwrap().len(), 1);
}

#[test]
fn rotation_keeps_newest_ten_per_file() {
    let (_tmp, config, store) = setup();
    for i in 0..13 {
        store.create(&config, at(1_000 + i)).unwrap();
    }
    let kept = store.list(&config).unwrap();
    assert_eq!(kept.len(), KEEP_PER_FILE);
    let newest = kept[0].file_name().unwrap().to_str().unwrap().to_owned();
    let oldest = kept[KEEP_PER_FILE - 1]
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_owned();
    assert!(newest.ends_with(&utc_stamp(at(1_012))), "{newest}");
    assert!(oldest.ends_with(&utc_stamp(at(1_003))), "{oldest}");
}

#[test]
fn two_backups_in_the_same_millisecond_do_not_collide() {
    let (_tmp, config, store) = setup();
    let a = store.create(&config, at(5)).unwrap();
    let b = store.create(&config, at(5)).unwrap();
    assert_ne!(a, b);
}

#[test]
fn write_with_backup_backs_up_old_content_then_writes() {
    let (_tmp, config, store) = setup();
    let before = hash_file(&config).unwrap();
    let out = write_with_backup(&config, b"Host new\n", Some(&before), &store, at(7)).unwrap();
    assert_eq!(fs::read(&config).unwrap(), b"Host new\n");
    assert_eq!(
        fs::read(&out.backup).unwrap(),
        b"Host a\n  HostName a.example\n"
    );
    assert_eq!(out.new_hash, hash_bytes(b"Host new\n"));
    assert_eq!(out.target, config);
}

#[test]
fn changed_file_is_a_conflict_and_is_not_written() {
    let (_tmp, config, store) = setup();
    let stale = hash_bytes(b"something else");
    let err = write_with_backup(&config, b"x", Some(&stale), &store, at(7)).unwrap_err();
    assert!(matches!(err, FsError::Conflict(_)), "{err}");
    assert_eq!(
        fs::read(&config).unwrap(),
        b"Host a\n  HostName a.example\n"
    );
    assert_eq!(store.list(&config).unwrap().len(), 0);
}

#[test]
fn read_only_file_is_refused() {
    let (_tmp, config, store) = setup();
    let mut perms = fs::metadata(&config).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&config, perms).unwrap();
    let err = write_with_backup(&config, b"x", None, &store, at(7)).unwrap_err();
    assert!(matches!(err, FsError::ReadOnly(_)), "{err}");
    let mut perms = fs::metadata(&config).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    fs::set_permissions(&config, perms).unwrap();
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;

    use rooty_fsutil::resolve_link_chain;

    use super::*;

    fn mode(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn backup_folder_is_user_only_and_backup_keeps_permissions() {
        let (_tmp, config, store) = setup();
        fs::set_permissions(&config, fs::Permissions::from_mode(0o640)).unwrap();
        let backup = store.create(&config, at(1)).unwrap();
        assert_eq!(mode(store.dir()), 0o700);
        assert_eq!(mode(&backup), 0o640);
    }

    #[test]
    fn existing_backup_folder_is_tightened() {
        let (_tmp, config, store) = setup();
        fs::create_dir(store.dir()).unwrap();
        fs::set_permissions(store.dir(), fs::Permissions::from_mode(0o755)).unwrap();
        store.create(&config, at(1)).unwrap();
        assert_eq!(mode(store.dir()), 0o700);
    }

    #[test]
    fn atomic_write_preserves_permissions() {
        let (_tmp, config, _) = setup();
        fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
        write_atomic(&config, b"Host b\n").unwrap();
        assert_eq!(mode(&config), 0o600);
    }

    #[test]
    fn link_chain_is_resolved_and_links_are_left_alone() {
        let (tmp, config, store) = setup();
        // dotfiles/ssh_config <- ~/.ssh/config-link (relative) <- ~/.ssh/main (absolute)
        let dotfiles = tmp.path().join("dotfiles");
        fs::create_dir(&dotfiles).unwrap();
        let real = dotfiles.join("ssh_config");
        fs::rename(&config, &real).unwrap();
        let ssh = config.parent().unwrap();
        let mid = ssh.join("config-link");
        symlink("../dotfiles/ssh_config", &mid).unwrap();
        symlink(&mid, &config).unwrap();

        assert_eq!(
            resolve_link_chain(&config).unwrap(),
            ssh.join("../dotfiles/ssh_config")
        );
        let out = write_with_backup(&config, b"Host linked\n", None, &store, at(3)).unwrap();
        assert_eq!(fs::read(&real).unwrap(), b"Host linked\n");
        assert!(
            fs::symlink_metadata(&config)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(fs::symlink_metadata(&mid).unwrap().file_type().is_symlink());
        assert!(
            out.backup
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("ssh_config.")
        );
    }

    #[test]
    fn link_loop_is_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        let b = tmp.path().join("b");
        symlink(&b, &a).unwrap();
        symlink(&a, &b).unwrap();
        assert!(matches!(resolve_link_chain(&a), Err(FsError::LinkLoop(_))));
    }

    #[test]
    fn failed_write_leaves_old_file_intact() {
        let (_tmp, config, _) = setup();
        let dir = config.parent().unwrap();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o500)).unwrap();
        let result = write_atomic(&config, b"new");
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        if nix_is_root() {
            return; // root ignores folder permissions; nothing to assert
        }
        assert!(result.is_err());
        assert_eq!(
            fs::read(&config).unwrap(),
            b"Host a\n  HostName a.example\n"
        );
        assert_eq!(
            fs::read_dir(dir).unwrap().count(),
            1,
            "no temporary file left"
        );
    }

    fn nix_is_root() -> bool {
        std::process::Command::new("id")
            .arg("-u")
            .output()
            .is_ok_and(|o| o.stdout.starts_with(b"0\n"))
    }
}

#[cfg(windows)]
#[test]
fn backup_folder_acl_has_only_the_user_and_system_accounts() {
    let (_tmp, config, store) = setup();
    store.create(&config, at(1)).unwrap();
    let out = std::process::Command::new("icacls")
        .arg(store.dir())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
    let user = std::env::var("USERNAME").unwrap().to_lowercase();
    let dir = store.dir().to_string_lossy().to_lowercase();
    let entries: Vec<&str> = text
        .lines()
        .map(|l| l.trim().trim_start_matches(dir.as_str()).trim())
        .filter(|l| l.contains(":("))
        .collect();
    assert!(entries.iter().any(|e| e.contains(&user)), "{text}");
    for e in &entries {
        assert!(!e.contains("(i)"), "inherited entry left: {e}");
        let allowed = e.contains(&user)
            || e.starts_with("nt authority\\system:")
            || e.starts_with("builtin\\administrators:");
        assert!(allowed, "unexpected entry {e} in {text}");
    }
}

#[test]
fn rfc3339_round_trips_and_rejects_bad_input() {
    use rooty_fsutil::time::{parse_rfc3339, rfc3339};
    let t = at(1_796_984_100);
    assert_eq!(rfc3339(t), "2026-12-11T10:15:00Z");
    assert_eq!(parse_rfc3339("2026-12-11T10:15:00Z"), Some(t));
    assert_eq!(parse_rfc3339("2026-12-11T12:15:00+02:00"), Some(t));
    assert_eq!(
        parse_rfc3339("2026-12-11T10:15:00.5Z"),
        Some(t + Duration::from_millis(500))
    );
    for bad in [
        "",
        "2026-13-01T00:00:00Z",
        "2026-02-30T00:00:00Z",
        "2026-12-11 10:15",
        "x",
    ] {
        assert_eq!(parse_rfc3339(bad), None, "{bad}");
    }
}
