//! T111: renaming or deleting a tag across files — pre-check, partial-failure rollback only
//! of files that still hold what Rooty wrote, and the review list for the others (FR-013b).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rooty_fsutil::{BackupStore, FsError};
use rooty_sshconfig::ConfigSource;
use rooty_sshconfig::tag_ops::{TagOp, TagOpError, apply, plan, write_all};

struct Fixture {
    dir: tempfile::TempDir,
    files: Vec<PathBuf>,
    store: BackupStore,
}

const A: &str = "Host a\n  #rooty:tags web, prod\n";
const B: &str = "Host b\n  #rooty:tags Web\n";
const C: &str = "Host c\n  #rooty:tags db\n";
const D: &str = "Host d\n  #rooty:tags web\n";

fn fixture(contents: &[&str]) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<PathBuf> = contents
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let p = dir.path().join(format!("f{i}.conf"));
            fs::write(&p, c).unwrap();
            p
        })
        .collect();
    let store = BackupStore::new(dir.path());
    Fixture { dir, files, store }
}

impl Fixture {
    fn sources(&self) -> Vec<ConfigSource> {
        self.files
            .iter()
            .map(|p| ConfigSource::read(p).unwrap())
            .collect()
    }

    fn read(&self, i: usize) -> String {
        fs::read_to_string(&self.files[i]).unwrap()
    }
}

fn rename(from: &str, to: &str) -> TagOp {
    TagOp::Rename {
        from: from.to_owned(),
        to: to.to_owned(),
    }
}

fn set_read_only(path: &Path, on: bool) {
    let mut p = fs::metadata(path).unwrap().permissions();
    p.set_readonly(on);
    fs::set_permissions(path, p).unwrap();
}

#[test]
fn plan_touches_only_files_with_the_tag() {
    let f = fixture(&[A, B, C]);
    let p = plan(&f.sources(), &rename("WEB", "frontend")).unwrap();
    let paths: Vec<&Path> = p.iter().map(|w| w.path.as_path()).collect();
    assert_eq!(paths, [f.files[0].as_path(), f.files[1].as_path()]);
    assert!(plan(&f.sources(), &rename("web", "a,b")).is_err());
}

#[test]
fn rename_and_delete_apply_to_every_file() {
    let f = fixture(&[A, B, C]);
    let written = apply(
        &plan(&f.sources(), &rename("web", "frontend")).unwrap(),
        &f.store,
        SystemTime::now(),
    )
    .unwrap();
    assert_eq!(written.len(), 2);
    assert_eq!(f.read(0), "Host a\n  #rooty:tags frontend, prod\n");
    assert_eq!(f.read(1), "Host b\n  #rooty:tags frontend\n");
    assert_eq!(f.read(2), C);
    for w in &written {
        assert!(w.backup.exists());
    }
    apply(
        &plan(
            &f.sources(),
            &TagOp::Delete {
                name: "Frontend".into(),
            },
        )
        .unwrap(),
        &f.store,
        SystemTime::now(),
    )
    .unwrap();
    assert_eq!(f.read(0), "Host a\n  #rooty:tags prod\n");
    assert_eq!(f.read(1), "Host b\n");
}

#[test]
fn a_failed_pre_check_changes_nothing_and_names_the_blocking_files() {
    let f = fixture(&[A, B, D]);
    let p = plan(&f.sources(), &rename("web", "x")).unwrap();
    set_read_only(&f.files[1], true);
    fs::write(&f.files[2], "Host d\n  #rooty:tags web, edited\n").unwrap();
    let err = apply(&p, &f.store, SystemTime::now()).unwrap_err();
    let TagOpError::Blocked(blocked) = err else {
        panic!("{err:?}")
    };
    assert_eq!(blocked.len(), 2);
    assert!(matches!(blocked[0], (ref p, FsError::ReadOnly(_)) if *p == f.files[1]));
    assert!(matches!(blocked[1], (ref p, FsError::Conflict(_)) if *p == f.files[2]));
    assert_eq!(f.read(0), A, "nothing written");
    assert!(!f.store.dir().exists(), "no backups");
    set_read_only(&f.files[1], false);
}

#[test]
fn a_failure_partway_restores_files_rooty_wrote() {
    let f = fixture(&[A, B, D]);
    let p = plan(&f.sources(), &rename("web", "x")).unwrap();
    let third = f.files[2].clone();
    // The third file turns read-only after the pre-check passed.
    let err = write_all(&p, &f.store, SystemTime::now(), &mut |i| {
        if i == 2 {
            set_read_only(&third, true);
        }
    })
    .unwrap_err();
    let TagOpError::Failed {
        path,
        error,
        restored,
        needs_review,
    } = err
    else {
        panic!("{err:?}")
    };
    assert_eq!(path, f.files[2]);
    assert!(matches!(*error, FsError::ReadOnly(_)));
    assert_eq!(restored, [f.files[0].clone(), f.files[1].clone()]);
    assert_eq!(needs_review.len(), 0);
    assert_eq!(f.read(0), A);
    assert_eq!(f.read(1), B);
    assert_eq!(f.read(2), D);
    set_read_only(&third, false);
}

#[test]
fn files_changed_by_others_after_rooty_wrote_them_are_listed_not_restored() {
    let f = fixture(&[A, B, D]);
    let p = plan(&f.sources(), &rename("web", "x")).unwrap();
    let (first, third) = (f.files[0].clone(), f.files[2].clone());
    let edited = "Host a\n  #rooty:tags x, prod\n  User someone\n";
    let err = write_all(&p, &f.store, SystemTime::now(), &mut |i| {
        if i == 2 {
            fs::write(&first, edited).unwrap();
            set_read_only(&third, true);
        }
    })
    .unwrap_err();
    let TagOpError::Failed {
        restored,
        needs_review,
        ..
    } = err
    else {
        panic!("{err:?}")
    };
    assert_eq!(restored, [f.files[1].clone()]);
    assert_eq!(needs_review.len(), 1);
    assert_eq!(needs_review[0].path, f.files[0]);
    assert_eq!(fs::read_to_string(&needs_review[0].backup).unwrap(), A);
    assert_eq!(f.read(0), edited, "left alone");
    assert_eq!(f.read(1), B);
    set_read_only(&third, false);
    drop(f.dir);
}
