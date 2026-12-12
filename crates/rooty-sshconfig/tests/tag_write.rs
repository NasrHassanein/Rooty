//! T110: tag writes refuse read-only and changed files, write through symbolic links, and
//! back up first (FR-007, FR-007a, FR-007b, FR-013a).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::time::SystemTime;

use rooty_fsutil::{BackupStore, FsError, hash_bytes};
use rooty_sshconfig::ConfigSource;
use rooty_sshconfig::write::{TagWriteError, check_writable, set_host_tags};

const CONFIG: &str = "Host a\n  User u\n";

fn tags(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

fn set_read_only(path: &Path, on: bool) {
    let mut p = fs::metadata(path).unwrap().permissions();
    p.set_readonly(on);
    fs::set_permissions(path, p).unwrap();
}

#[test]
fn writes_tags_backs_up_and_returns_the_new_hash() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config");
    fs::write(&cfg, CONFIG).unwrap();
    let store = BackupStore::new(dir.path());
    let before = hash_bytes(CONFIG.as_bytes());
    let out = set_host_tags(
        &cfg,
        0,
        &tags(&["prod"]),
        &before,
        &store,
        SystemTime::now(),
    )
    .unwrap();
    let now = fs::read_to_string(&cfg).unwrap();
    assert_eq!(now, "Host a\n  #rooty:tags prod\n  User u\n");
    assert_eq!(out.new_hash, hash_bytes(now.as_bytes()));
    assert_eq!(fs::read_to_string(&out.backup).unwrap(), CONFIG);
    assert!(store.contains(&out.backup));
}

#[test]
fn a_file_changed_on_disk_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config");
    fs::write(&cfg, CONFIG).unwrap();
    let loaded = hash_bytes(CONFIG.as_bytes());
    fs::write(&cfg, "Host a\n  User other\n").unwrap();
    let store = BackupStore::new(dir.path());
    let err =
        set_host_tags(&cfg, 0, &tags(&["x"]), &loaded, &store, SystemTime::now()).unwrap_err();
    assert!(
        matches!(err, TagWriteError::Fs(FsError::Conflict(_))),
        "{err:?}"
    );
    assert_eq!(fs::read_to_string(&cfg).unwrap(), "Host a\n  User other\n");
    assert!(!store.dir().exists(), "no backup when nothing is written");
}

#[test]
fn a_read_only_file_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config");
    fs::write(&cfg, CONFIG).unwrap();
    set_read_only(&cfg, true);
    let hash = hash_bytes(CONFIG.as_bytes());
    assert!(ConfigSource::read(&cfg).unwrap().read_only);
    assert!(matches!(
        check_writable(&cfg, &hash),
        Err(FsError::ReadOnly(_))
    ));
    let store = BackupStore::new(dir.path());
    let err = set_host_tags(&cfg, 0, &tags(&["x"]), &hash, &store, SystemTime::now()).unwrap_err();
    assert!(
        matches!(err, TagWriteError::Fs(FsError::ReadOnly(_))),
        "{err:?}"
    );
    assert_eq!(fs::read_to_string(&cfg).unwrap(), CONFIG);
    set_read_only(&cfg, false);
}

#[test]
fn a_header_that_is_not_a_host_line_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("config");
    fs::write(&cfg, CONFIG).unwrap();
    let store = BackupStore::new(dir.path());
    let hash = hash_bytes(CONFIG.as_bytes());
    let err = set_host_tags(&cfg, 1, &tags(&["x"]), &hash, &store, SystemTime::now()).unwrap_err();
    assert!(matches!(err, TagWriteError::Edit(_)), "{err:?}");
    assert_eq!(fs::read_to_string(&cfg).unwrap(), CONFIG);
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_followed_and_kept() {
    let dir = tempfile::tempdir().unwrap();
    let dotfiles = dir.path().join("dotfiles");
    fs::create_dir(&dotfiles).unwrap();
    let real = dotfiles.join("ssh_config");
    fs::write(&real, CONFIG).unwrap();
    let ssh = dir.path().join("ssh");
    fs::create_dir(&ssh).unwrap();
    let link = ssh.join("config");
    std::os::unix::fs::symlink("../dotfiles/ssh_config", &link).unwrap();
    let store = BackupStore::new(&ssh);
    let hash = hash_bytes(CONFIG.as_bytes());
    let out = set_host_tags(&link, 0, &tags(&["x"]), &hash, &store, SystemTime::now()).unwrap();
    assert_eq!(
        fs::canonicalize(&out.target).unwrap(),
        fs::canonicalize(&real).unwrap()
    );
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        "Host a\n  #rooty:tags x\n  User u\n"
    );
    assert_eq!(fs::read_to_string(&out.backup).unwrap(), CONFIG);
}
