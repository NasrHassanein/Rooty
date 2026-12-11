//! T022: log rotation, pruning, debug expiry and redaction (FR-029, FR-030; research R34).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use rooty_app::logging::{
    DEBUG_DURATION, DebugTimer, LOG_FILE, LevelSwitch, LogLayer, MAX_FILE_BYTES, MAX_FILES,
    StartLevel, prune_old_logs, rotating_writer, start_level,
};
use tracing_subscriber::layer::SubscriberExt;

#[test]
fn rotates_at_two_megabytes_and_keeps_five_files() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = rotating_writer(dir.path());
    let line = [b'x'; 1023];
    for _ in 0..(12 * 1024) {
        w.write_all(&line).unwrap();
        w.write_all(b"\n").unwrap();
    }
    w.flush().unwrap();
    let mut files: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap())
        .collect();
    files.sort_by_key(std::fs::DirEntry::file_name);
    assert_eq!(files.len(), MAX_FILES, "{files:?}");
    for f in &files {
        let name = f.file_name().into_string().unwrap();
        assert!(name.starts_with(LOG_FILE), "{name}");
        let len = usize::try_from(f.metadata().unwrap().len()).unwrap();
        assert!(len <= MAX_FILE_BYTES, "{name}: {len}");
    }
    let total: u64 = files.iter().map(|f| f.metadata().unwrap().len()).sum();
    assert!(total <= 10 * 1024 * 1024);
}

#[test]
fn prunes_files_older_than_fourteen_days_but_not_future_ones() {
    let dir = tempfile::tempdir().unwrap();
    let now = SystemTime::now();
    let day = Duration::from_hours(24);
    let make = |name: &str, modified: SystemTime| {
        let path = dir.path().join(name);
        fs::write(&path, "x").unwrap();
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
    };
    make("rooty.log", now);
    make("rooty.log.1", now.checked_sub(13 * day).unwrap());
    make("rooty.log.2", now.checked_sub(15 * day).unwrap());
    make("rooty.log.3", now + 30 * day);
    make("other.txt", now.checked_sub(100 * day).unwrap());
    let deleted = prune_old_logs(dir.path(), now).unwrap();
    assert_eq!(deleted, [dir.path().join("rooty.log.2")]);
    assert!(dir.path().join("rooty.log.3").exists(), "future-dated kept");
    assert!(
        dir.path().join("other.txt").exists(),
        "only log files are touched"
    );
}

#[test]
fn debug_lasts_twenty_four_hours_of_running_time() {
    let t0 = Instant::now();
    let timer = DebugTimer::enabled_now(t0);
    assert!(!timer.expired(t0 + DEBUG_DURATION.checked_sub(Duration::from_secs(1)).unwrap()));
    assert!(timer.expired(t0 + DEBUG_DURATION));
    let resumed = DebugTimer::resumed(t0, Duration::from_hours(2));
    assert!(resumed.expired(t0 + Duration::from_hours(2)));
    let capped = DebugTimer::resumed(t0, Duration::from_hours(100));
    assert!(capped.expired(t0 + DEBUG_DURATION));
}

#[test]
fn start_rule_reverts_past_or_far_future_end_times() {
    let now = SystemTime::now();
    let h = Duration::from_hours(1);
    assert_eq!(
        start_level(true, Some(now + 3 * h), now),
        StartLevel::Debug { remaining: 3 * h }
    );
    assert_eq!(
        start_level(true, Some(now + 24 * h), now),
        StartLevel::Debug { remaining: 24 * h }
    );
    assert_eq!(
        start_level(true, Some(now.checked_sub(h).unwrap()), now),
        StartLevel::Info,
        "past"
    );
    assert_eq!(
        start_level(true, Some(now + 25 * h), now),
        StartLevel::Info,
        "> 24 h ahead"
    );
    assert_eq!(
        start_level(true, None, now),
        StartLevel::Info,
        "no end time"
    );
    assert_eq!(start_level(false, Some(now + h), now), StartLevel::Info);
}

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn capture(debug: bool, f: impl FnOnce()) -> String {
    let out = Captured::default();
    let level = LevelSwitch::default();
    level.set_debug(debug);
    let subscriber =
        tracing_subscriber::registry().with(LogLayer::new(Box::new(out.clone()), level));
    tracing::subscriber::with_default(subscriber, f);
    String::from_utf8(out.0.lock().unwrap().clone()).unwrap()
}

#[test]
fn secrets_terminal_io_and_history_are_never_written() {
    let text = capture(true, || {
        tracing::info!(host = "web1", password = "hunter2", "connected");
        tracing::info!(
            ssh_passphrase = "abc",
            api_token = "t0k",
            Secret = "s",
            "fields dropped"
        );
        tracing::info!(target: "rooty::pty", bytes = "ls -la", "terminal output");
        tracing::info!(target: "rooty_terminal::io::reader", "nested target");
        tracing::info!(target: "rooty::history", alias = "web1", "history record");
        tracing::info!(target: "rooty::historyx", "different target is logged");
    });
    assert!(text.contains("connected host=\"web1\""), "{text}");
    for secret in [
        "hunter2",
        "abc",
        "t0k",
        "\"s\"",
        "ls -la",
        "nested target",
        "history record",
    ] {
        assert!(!text.contains(secret), "{secret} leaked: {text}");
    }
    assert!(text.contains("different target is logged"));
}

#[test]
fn debug_events_only_at_debug_level() {
    let info = capture(false, || {
        tracing::debug!("detail");
        tracing::info!("event");
    });
    assert!(!info.contains("detail") && info.contains("event"), "{info}");
    let debug = capture(true, || tracing::debug!("detail"));
    assert!(
        debug.contains("DEBUG") && debug.contains("detail"),
        "{debug}"
    );
}
