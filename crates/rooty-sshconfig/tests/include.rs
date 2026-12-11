//! T045: Include globs, depth, cycles, missing files, and the backup folder (FR-002, FR-007a).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

use rooty_sshconfig::include::{LoadOptions, MAX_INCLUDE_DEPTH, glob};
use rooty_sshconfig::{BlockKind, ConfigSet};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/configs")
}

fn load(root: &Path, ssh_dir: &Path) -> ConfigSet {
    ConfigSet::load(&LoadOptions {
        root: root.to_owned(),
        ssh_dir: ssh_dir.to_owned(),
        home: ssh_dir.to_owned(),
    })
}

fn hosts(set: &ConfigSet) -> Vec<String> {
    set.blocks
        .iter()
        .filter_map(|b| match &b.kind {
            BlockKind::Host { patterns } => Some(patterns.join(" ")),
            _ => None,
        })
        .collect()
}

fn ids(set: &ConfigSet) -> Vec<(&'static str, usize)> {
    set.problems()
        .map(|p| (p.message_id, p.line_number))
        .collect()
}

#[test]
fn reference_includes_are_read_in_glob_order_before_later_lines() {
    let set = load(&fixtures().join("reference.conf"), &fixtures());
    let names: Vec<String> = set
        .sources
        .iter()
        .map(|s| s.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["reference.conf", "10-team.conf", "20-ops.conf"]);
    let h = hosts(&set);
    assert_eq!(&h[..3], ["team-a", "team-b team-b.alias", "ops-console"]);
    assert_eq!(h[3], "web1 web1.prod.example.com");
    assert!(ids(&set).contains(&("problem-include-missing", 6)));
    assert!(set.watch_paths().iter().any(|p| p.ends_with("includes")));
}

#[test]
fn cycle_is_reported_and_reading_stops() {
    let set = load(&fixtures().join("include-cycle.conf"), &fixtures());
    assert_eq!(set.sources.len(), 1);
    assert!(ids(&set).contains(&("problem-include-cycle", 3)));
    assert_eq!(hosts(&set), ["cycle-host"]);
}

#[test]
fn depth_is_limited_to_sixteen() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..20 {
        fs::write(
            dir.path().join(format!("c{i}")),
            format!("Include c{}\nHost h{i}\n", i + 1),
        )
        .unwrap();
    }
    let set = load(&dir.path().join("c0"), dir.path());
    assert_eq!(set.sources.len(), MAX_INCLUDE_DEPTH + 1);
    let p = set
        .problems()
        .find(|p| p.message_id == "problem-include-depth")
        .unwrap();
    assert!(p.path.ends_with(format!("c{MAX_INCLUDE_DEPTH}")));
}

#[test]
fn backup_folder_is_never_included() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = dir.path();
    fs::create_dir(ssh.join(".rooty-backups")).unwrap();
    fs::write(
        ssh.join(".rooty-backups/config.abcd1234.20261211T101500.000Z"),
        "Host from-backup\n",
    )
    .unwrap();
    fs::write(ssh.join("extra"), "Host extra\n").unwrap();
    fs::write(
        ssh.join("config"),
        "Include ~/.ssh-like/*\nInclude extra\nInclude .rooty-backups/*\nInclude .*/config*\nHost main\n",
    )
    .unwrap();
    let set = load(&ssh.join("config"), ssh);
    assert_eq!(hosts(&set), ["extra", "main"]);
    assert!(
        !set.sources
            .iter()
            .any(|s| s.path.to_string_lossy().contains(".rooty-backups"))
    );
}

#[test]
fn star_does_not_match_dot_files_and_results_are_sorted() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["b.conf", "a.conf", ".hidden.conf"] {
        fs::write(dir.path().join(n), "").unwrap();
    }
    let found: Vec<String> = glob(&dir.path().join("*.conf"))
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(found, ["a.conf", "b.conf"]);
    assert_eq!(glob(&dir.path().join(".*.conf")).len(), 1);
}

#[test]
fn include_inside_a_host_block_is_guarded_and_outer_block_resumes() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("inner"),
        "User inner\nHost nested\nPort 2\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("config"),
        "Host outer\nInclude inner\nPort 1\nHost *\nUser star\n",
    )
    .unwrap();
    let set = load(&dir.path().join("config"), dir.path());
    let outer = set.resolve("outer");
    assert_eq!(
        (outer.effective.user.as_deref(), outer.effective.port),
        (Some("inner"), 1)
    );
    // `nested` needs both `Host outer` and `Host nested` to match: never for `nested` alone.
    assert_eq!(set.resolve("nested").effective.port, 22);
}

#[test]
fn missing_root_gives_an_empty_set() {
    let dir = tempfile::tempdir().unwrap();
    let set = load(&dir.path().join("nope"), dir.path());
    assert_eq!((set.sources.len(), set.root_error.is_none()), (0, true));
}

#[cfg(windows)]
#[test]
fn verbatim_windows_paths_are_not_globs() {
    let dir = tempfile::tempdir().unwrap();
    let ssh = std::fs::canonicalize(dir.path()).unwrap();
    assert!(ssh.to_string_lossy().starts_with(r"\\?\"));
    std::fs::write(
        ssh.join("config"),
        "Include later.conf\nInclude conf.d/*.conf\n",
    )
    .unwrap();
    let set = ConfigSet::load(&LoadOptions {
        root: ssh.join("config"),
        home: ssh.clone(),
        ssh_dir: ssh.clone(),
    });
    assert_eq!(set.include_files, [ssh.join("later.conf")]);
    assert_eq!(set.include_dirs, [ssh.join("conf.d")]);
}
