//! Reset Rooty (FR-036): the exact deletion list, credentials and link registration only when
//! asked, and `~/.ssh` untouched.
#![allow(clippy::unwrap_used)]

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use rooty_app::reset::{CATEGORIES, execute, plan};
use rooty_settings::Paths;

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A Linux-style layout in a temp home, with an `~/.ssh` full of things Reset must not touch.
fn layout(root: &Path) -> Paths {
    let home = root.join("home");
    let paths = Paths {
        config: home.join(".config/rooty"),
        state: home.join(".local/state/rooty"),
        data: home.join(".local/share/rooty"),
        logs: home.join(".local/state/rooty/logs"),
        ssh: home.join(".ssh"),
        runtime: root.join("run"),
    };
    write(&paths.config.join("settings.toml"), "x");
    write(&paths.config.join("keymap.toml"), "x");
    write(&paths.config.join("themes/mine.toml"), "x");
    write(&paths.state.join("history.toml"), "x");
    write(&paths.state.join("session-layout.toml"), "x");
    write(&paths.state.join("crash-reports/crash-1-0.json"), "{}");
    write(&paths.data.join("updater.toml"), "x");
    write(&paths.logs.join("rooty.log"), "x");
    write(&paths.ssh.join("config"), "Host a\n  # rooty:tags=x\n");
    write(&paths.ssh.join("known_hosts"), "a ssh-ed25519 AAAA\n");
    write(&paths.ssh.join(".rooty-backups/config.1"), "old");
    write(&home.join("unrelated.txt"), "keep");
    paths
}

fn tree(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                let bytes = fs::read(&p).unwrap();
                out.push((p, bytes));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn the_list_is_exactly_rootys_own_folders() {
    let dir = tempfile::tempdir().unwrap();
    let paths = layout(dir.path());
    let p = plan(&paths, false, false);
    // The logs folder lies inside the state folder: only the outer one is listed.
    assert_eq!(
        p.folders,
        [
            paths.config.clone(),
            paths.state.clone(),
            paths.data.clone()
        ]
    );
    assert_eq!(p.refused.len(), 0);
    assert!(!p.credentials && !p.unregister_links);
    assert_eq!(
        CATEGORIES.len(),
        8,
        "settings, keymap, themes, history, tabs, updater, logs, crash reports"
    );
}

#[test]
fn nested_macos_folders_collapse_to_the_outer_one() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let app = home.join("Library/Application Support/dev.rooty.Rooty");
    let paths = Paths {
        config: app.clone(),
        state: app.join("state"),
        data: app.clone(),
        logs: home.join("Library/Logs/Rooty"),
        ssh: home.join(".ssh"),
        runtime: dir.path().join("run"),
    };
    let p = plan(&paths, false, false);
    assert_eq!(p.folders, [app, home.join("Library/Logs/Rooty")]);
}

#[test]
fn a_folder_that_would_reach_ssh_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = layout(dir.path());
    let home = paths.ssh.parent().unwrap().to_path_buf();
    paths.config = home.clone(); // misconfigured: the home folder itself
    paths.data = paths.ssh.join("rooty"); // inside ~/.ssh
    paths.state = paths.ssh.clone(); // ~/.ssh itself
    let p = plan(&paths, false, false);
    assert_eq!(
        p.refused,
        [home, paths.state.clone(), paths.ssh.join("rooty")]
    );
    assert_eq!(p.folders, [paths.logs.clone()]);
    let report = execute(&p, || Ok(()), || Ok(()));
    assert!(report.is_clean());
    assert!(paths.ssh.join("config").is_file());
}

#[test]
fn reset_deletes_rooty_data_and_leaves_ssh_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    let paths = layout(dir.path());
    let home = paths.ssh.parent().unwrap().to_path_buf();
    let ssh_before = tree(&paths.ssh);
    let p = plan(&paths, false, false);
    let report = execute(
        &p,
        || panic!("links not asked for"),
        || panic!("credentials not asked for"),
    );
    assert!(report.is_clean(), "{report:?}");
    for gone in [&paths.config, &paths.state, &paths.data, &paths.logs] {
        assert!(!gone.exists(), "{}", gone.display());
    }
    assert_eq!(tree(&paths.ssh), ssh_before, "~/.ssh is byte-identical");
    assert!(paths.ssh.join(".rooty-backups/config.1").is_file());
    assert!(home.join("unrelated.txt").is_file());
}

#[test]
fn credentials_and_the_link_registration_go_only_when_asked() {
    let dir = tempfile::tempdir().unwrap();
    let paths = layout(dir.path());
    let (links, creds) = (Cell::new(0), Cell::new(0));
    let p = plan(&paths, true, true);
    let report = execute(
        &p,
        || {
            links.set(links.get() + 1);
            Ok(())
        },
        || {
            creds.set(creds.get() + 1);
            Ok(())
        },
    );
    assert!(report.is_clean());
    assert_eq!((links.get(), creds.get()), (1, 1));
    // The default plan asks for neither.
    let p = plan(&paths, false, false);
    assert!(!p.credentials);
}

#[test]
fn a_failure_is_reported_and_does_not_stop_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let paths = layout(dir.path());
    let p = plan(&paths, true, false);
    let report = execute(&p, || Ok(()), || Err("keychain locked".into()));
    assert_eq!(report.other_errors, ["keychain locked"]);
    assert!(!report.is_clean());
    assert!(!paths.config.exists(), "folders were still removed");
}

#[test]
fn a_missing_folder_is_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let paths = layout(dir.path());
    fs::remove_dir_all(&paths.data).unwrap();
    let report = execute(&plan(&paths, false, false), || Ok(()), || Ok(()));
    assert!(report.is_clean());
}

#[test]
fn unsent_crash_reports_are_deleted_with_the_state_folder() {
    let dir = tempfile::tempdir().unwrap();
    let paths = layout(dir.path());
    assert_eq!(rooty_app::crash::pending(&paths.state).len(), 1);
    execute(&plan(&paths, false, false), || Ok(()), || Ok(()));
    assert_eq!(rooty_app::crash::pending(&paths.state).len(), 0);
}
