//! T025: notice registry (FR-034) and the save-failure notice (FR-035).
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rooty_app::notices::{NoticeContent, NoticeKind, NoticeRegistry, Raised, Severity};
use rooty_app::save_monitor::{RETRY_INTERVAL, SaveMonitor, Saveable};
use rooty_fsutil::FsError;
use rooty_settings::SaveError;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn content(msg: &'static str) -> NoticeContent {
    NoticeContent::new(msg)
}

#[test]
fn ten_kinds_with_fixed_severity_and_dismissibility() {
    assert_eq!(NoticeKind::ALL.len(), 10);
    let errors = NoticeKind::ALL
        .iter()
        .filter(|k| k.severity() == Severity::Error)
        .count();
    let infos = NoticeKind::ALL
        .iter()
        .filter(|k| k.severity() == Severity::Info)
        .count();
    assert_eq!((errors, infos), (3, 2));
    for k in NoticeKind::ALL {
        assert_eq!(k.dismissible(), k.severity() != Severity::Error, "{k:?}");
    }
}

#[test]
fn ordered_by_severity_then_newest_first() {
    let mut r = NoticeRegistry::new();
    r.raise(NoticeKind::UpdateReady, content("a"), at(1));
    r.raise(NoticeKind::MetricsSlowed, content("b"), at(2));
    r.raise(NoticeKind::HostKeyChanged, content("c"), at(3));
    r.raise(NoticeKind::FileReset, content("d"), at(4));
    let kinds: Vec<_> = r.visible().iter().map(|n| n.kind).collect();
    assert_eq!(
        kinds,
        [
            NoticeKind::HostKeyChanged,
            NoticeKind::FileReset,
            NoticeKind::MetricsSlowed,
            NoticeKind::UpdateReady
        ]
    );
}

#[test]
fn announce_once_and_again_only_on_content_change() {
    let mut r = NoticeRegistry::new();
    let hosts = |h: &str| content("host-key").arg("hosts", h);
    assert_eq!(
        r.raise(NoticeKind::HostKeyChanged, hosts("web1"), at(1)),
        Raised::Appeared
    );
    assert_eq!(
        r.raise(NoticeKind::HostKeyChanged, hosts("web1"), at(2)),
        Raised::Unchanged
    );
    assert_eq!(
        r.raise(NoticeKind::HostKeyChanged, hosts("web1, db"), at(3)),
        Raised::Changed
    );
    assert_eq!(r.get(NoticeKind::HostKeyChanged).unwrap().revision, 2);
    assert_eq!(r.visible().len(), 1, "one notice per kind");
}

#[test]
fn dismissal_lasts_until_the_cause_occurs_again() {
    let mut r = NoticeRegistry::new();
    r.raise(
        NoticeKind::MetricsSlowed,
        content("slow").arg("n", "2"),
        at(1),
    );
    assert!(r.dismiss(NoticeKind::MetricsSlowed));
    assert!(r.is_empty());
    assert_eq!(
        r.raise(
            NoticeKind::MetricsSlowed,
            content("slow").arg("n", "2"),
            at(2)
        ),
        Raised::Unchanged
    );
    assert!(r.is_empty(), "same cause stays dismissed");
    assert_eq!(
        r.raise(
            NoticeKind::MetricsSlowed,
            content("slow").arg("n", "3"),
            at(3)
        ),
        Raised::Appeared
    );
    assert!(!r.is_empty());
}

#[test]
fn errors_cannot_be_dismissed_and_clear_when_resolved() {
    let mut r = NoticeRegistry::new();
    r.raise(NoticeKind::OpenSshMissing, content("ssh"), at(1));
    assert!(!r.dismiss(NoticeKind::OpenSshMissing));
    assert_eq!(r.visible().len(), 1);
    assert!(r.clear(NoticeKind::OpenSshMissing));
    assert!(r.is_empty());
    assert!(!r.clear(NoticeKind::OpenSshMissing));
}

#[test]
fn a_new_registry_shows_a_still_present_cause_again() {
    // Dismissals are in memory only: the next start raises the cause again and it shows.
    let mut r = NoticeRegistry::new();
    r.raise(NoticeKind::UpdateRolledBack, content("rb"), at(1));
    r.dismiss(NoticeKind::UpdateRolledBack);
    let mut next_start = NoticeRegistry::new();
    assert_eq!(
        next_start.raise(NoticeKind::UpdateRolledBack, content("rb"), at(2)),
        Raised::Appeared
    );
}

/// A store whose saves fail while `fail` is set.
struct Fake {
    path: PathBuf,
    dirty: bool,
    fail: bool,
    saves: u32,
}

impl Fake {
    fn new(name: &str) -> Self {
        Self {
            path: PathBuf::from(name),
            dirty: true,
            fail: false,
            saves: 0,
        }
    }
}

impl Saveable for Fake {
    fn is_dirty(&self) -> bool {
        self.dirty
    }
    fn flush(&mut self) -> Result<(), SaveError> {
        self.saves += 1;
        if self.fail {
            let source = std::io::Error::other("disk full");
            return Err(SaveError {
                path: self.path.clone(),
                source: FsError::Io {
                    op: "write",
                    path: self.path.clone(),
                    source,
                },
            });
        }
        self.dirty = false;
        Ok(())
    }
}

#[test]
fn could_not_save_is_raised_retried_every_five_minutes_and_cleared() {
    let mut settings = Fake::new("settings.toml");
    let mut history = Fake::new("history.toml");
    settings.fail = true;
    history.fail = true;
    let mut notices = NoticeRegistry::new();
    let mut monitor = SaveMonitor::new();
    let t0 = Instant::now();

    monitor.on_change(&mut [&mut settings, &mut history], &mut notices, t0, at(1));
    let n = notices.get(NoticeKind::CouldNotSave).unwrap();
    assert_eq!(n.content.args[0], ("count", "2".to_owned()));
    assert!(
        n.content.args[1].1.contains("settings.toml")
            && n.content.args[1].1.contains("history.toml")
    );
    assert_eq!(notices.visible().len(), 1, "one notice for all files");

    // Not yet due.
    monitor.tick(
        &mut [&mut settings, &mut history],
        &mut notices,
        t0 + Duration::from_secs(60),
        at(2),
    );
    assert_eq!(settings.saves, 1);

    // Due: retried; one file recovers, the notice now lists one file.
    history.fail = false;
    monitor.tick(
        &mut [&mut settings, &mut history],
        &mut notices,
        t0 + RETRY_INTERVAL,
        at(3),
    );
    assert_eq!(settings.saves, 2);
    assert_eq!(
        notices.get(NoticeKind::CouldNotSave).unwrap().content.args[0].1,
        "1"
    );

    // The other recovers on the next change: the notice clears.
    settings.fail = false;
    monitor.on_change(
        &mut [&mut settings, &mut history],
        &mut notices,
        t0 + RETRY_INTERVAL,
        at(4),
    );
    assert!(notices.get(NoticeKind::CouldNotSave).is_none());
    assert_eq!(monitor.failures().len(), 0);

    // Nothing failing: ticks do nothing.
    monitor.tick(
        &mut [&mut settings, &mut history],
        &mut notices,
        t0 + 3 * RETRY_INTERVAL,
        at(5),
    );
    assert_eq!(settings.saves, 3);
}

#[test]
fn real_store_failure_raises_the_notice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cfg").join("settings.toml");
    let (mut store, _) = rooty_settings::Store::open(
        rooty_settings::VersionedFile::new(&path, 1),
        at(1),
        |_, _| {},
    );
    store.update(|t| {
        t.insert("x".into(), toml::Value::Integer(1));
    });
    std::fs::write(dir.path().join("cfg"), "a file where the folder should be").unwrap();
    let mut notices = NoticeRegistry::new();
    let mut monitor = SaveMonitor::new();
    monitor.on_change(&mut [&mut store], &mut notices, Instant::now(), at(2));
    assert!(notices.get(NoticeKind::CouldNotSave).is_some());
    assert!(store.is_dirty());
}
