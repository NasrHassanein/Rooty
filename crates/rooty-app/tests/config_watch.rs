//! T052: config-path selection and reload within 5 s, including editors that save by
//! rename (FR-001, FR-005).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use rooty_app::config_watch::{ConfigWatcher, Targets, comparable, config_path, load};

const LIMIT: Duration = Duration::from_secs(5);

#[test]
fn config_path_selection() {
    let home = Path::new("/home/u");
    assert_eq!(config_path("", home), home.join(".ssh").join("config"));
    assert_eq!(config_path("  ", home), home.join(".ssh").join("config"));
    assert_eq!(
        config_path("~/work/ssh.conf", home),
        home.join("work/ssh.conf")
    );
    let abs = std::env::temp_dir().join("x.conf");
    assert_eq!(config_path(abs.to_str().unwrap(), home), abs);
}

struct Fixture {
    _dir: tempfile::TempDir,
    home: std::path::PathBuf,
    ssh: std::path::PathBuf,
    rx: Receiver<()>,
    watcher: ConfigWatcher,
}

fn start(config: Option<&str>) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let ssh = home.join(".ssh");
    fs::create_dir(&ssh).unwrap();
    if let Some(text) = config {
        fs::write(ssh.join("config"), text).unwrap();
    }
    fs::write(ssh.join("known_hosts"), "").unwrap();
    let loaded = load(&ssh.join("config"), &home);
    let (tx, rx) = channel();
    let watcher = ConfigWatcher::start(&loaded.set, move || {
        let _ = tx.send(());
    })
    .unwrap();
    // Let the OS watcher settle, then drop signals for the setup writes above: macOS can
    // deliver events from just before the watch started.
    std::thread::sleep(Duration::from_millis(600));
    while rx.try_recv().is_ok() {}
    Fixture {
        _dir: dir,
        home,
        ssh,
        rx,
        watcher,
    }
}

impl Fixture {
    fn changed(&self) -> bool {
        let got = self.rx.recv_timeout(LIMIT).is_ok();
        while self.rx.try_recv().is_ok() {}
        got
    }
    fn quiet(&self) -> bool {
        matches!(
            self.rx.recv_timeout(Duration::from_millis(1200)),
            Err(RecvTimeoutError::Timeout)
        )
    }
    fn reload(&mut self) -> Vec<String> {
        let loaded = load(&self.ssh.join("config"), &self.home);
        self.watcher.rewatch(&loaded.set);
        std::thread::sleep(Duration::from_millis(200));
        loaded
            .inventory
            .hosts
            .iter()
            .map(|h| h.id.clone())
            .collect()
    }
}

#[test]
fn write_in_place_is_seen() {
    let mut f = start(Some("Host a\n"));
    fs::write(f.ssh.join("config"), "Host a\nHost b\n").unwrap();
    assert!(f.changed());
    assert_eq!(f.reload(), ["a", "b"]);
}

#[test]
fn save_by_rename_is_seen_repeatedly() {
    let mut f = start(Some("Host a\n"));
    for (i, text) in ["Host one\n", "Host two\n"].iter().enumerate() {
        let tmp = f.ssh.join(format!(".config.swp{i}"));
        fs::write(&tmp, text).unwrap();
        fs::rename(&tmp, f.ssh.join("config")).unwrap();
        assert!(f.changed(), "save {i}");
        assert_eq!(f.reload(), [text.trim_start_matches("Host ").trim()]);
    }
}

#[test]
fn unrelated_files_next_to_the_config_do_not_reload() {
    let f = start(Some("Host a\n"));
    fs::write(f.ssh.join("known_hosts"), "x ssh-ed25519 AAAA\n").unwrap();
    fs::write(f.ssh.join("id_test.pub"), "key").unwrap();
    assert!(f.quiet());
}

#[test]
fn include_targets_and_glob_folders_are_watched() {
    let mut f = start(Some("Include later.conf\nInclude conf.d/*.conf\nHost a\n"));
    fs::write(f.ssh.join("later.conf"), "Host later\n").unwrap();
    assert!(f.changed(), "a missing include created later");
    assert_eq!(f.reload(), ["later", "a"]);
    fs::create_dir(f.ssh.join("conf.d")).unwrap();
    assert!(f.changed(), "the glob folder created");
    f.reload();
    fs::write(f.ssh.join("conf.d/x.conf"), "Host x\n").unwrap();
    assert!(f.changed(), "a new file matching the glob");
    assert_eq!(f.reload(), ["later", "x", "a"]);
    fs::write(f.ssh.join("conf.d/x.conf"), "Host y\n").unwrap();
    assert!(f.changed(), "an included file edited");
    assert_eq!(f.reload(), ["later", "y", "a"]);
}

#[test]
fn a_missing_config_created_later_is_seen() {
    let mut f = start(None);
    assert_eq!(f.reload(), Vec::<String>::new());
    fs::write(f.ssh.join("config"), "Host new\n").unwrap();
    assert!(f.changed());
    assert_eq!(f.reload(), ["new"]);
}

#[test]
fn relevance_rules() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let ssh = home.join(".ssh");
    fs::create_dir(&ssh).unwrap();
    fs::write(ssh.join("config"), "Include d/*\nInclude one\n").unwrap();
    let t = Targets::of(&load(&ssh.join("config"), home).set);
    assert!(t.is_relevant(&ssh.join("config")));
    assert!(t.is_relevant(&ssh.join("one")));
    assert!(t.is_relevant(&ssh.join("d").join("new")));
    assert!(t.is_relevant(&ssh), "the folder itself replaced");
    assert!(!t.is_relevant(&ssh.join("known_hosts")));
    assert!(
        t.folders().contains(&comparable(&ssh)),
        "folders are compared in canonical form"
    );
}
