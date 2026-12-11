//! T081: history file contract — running records, 5-minute duration updates,
//! `ended_unexpectedly` at start, 90-day pruning by date, future-dated records kept, orphans,
//! clear per host and all (contracts/history-file.md; FR-017i, FR-038).
#![allow(clippy::unwrap_used)]

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rooty_fsutil::time::parse_rfc3339;
use rooty_settings::history::{EndReason, Failure, History, KEEP_DAYS, RUNNING_UPDATE};

const DAY: u64 = 86_400;

fn at(s: &str) -> SystemTime {
    parse_rfc3339(s).unwrap()
}

fn round_trip(h: &History) -> History {
    let text = toml::to_string(&h.to_table()).unwrap();
    let (back, warnings) = History::from_table(&text.parse().unwrap());
    assert!(warnings.is_empty(), "{warnings:?}");
    back
}

#[test]
fn the_contract_example_reads_and_writes() {
    let text = r#"
[[record]]
host = "web1"
started_at = "2026-12-11T09:00:00Z"
duration_secs = 3600
end = "user_closed"

[[record]]
host = "db.stg"
started_at = "2026-12-11T09:05:00Z"
duration_secs = 0
end = "failed"
failure = "unreachable"

[[record]]
host = "bad"
started_at = "yesterday"
duration_secs = 1
end = "user_closed"

[orphaned]
"old-host" = "2026-12-01T00:00:00Z"
"#;
    let (h, warnings) = History::from_table(&text.parse().unwrap());
    assert_eq!(
        warnings.len(),
        1,
        "invalid entries are skipped with a warning"
    );
    let r: Vec<_> = h.records().collect();
    assert_eq!(r.len(), 2);
    assert_eq!(r[1].end, EndReason::Failed(Failure::Unreachable));
    assert_eq!(
        h.orphaned_since("old-host"),
        Some(at("2026-12-01T00:00:00Z"))
    );
    assert_eq!(round_trip(&h), h);
    let out = toml::to_string(&h.to_table()).unwrap();
    assert!(out.contains("failure = \"unreachable\""));
    assert!(!out.contains("bad"));
}

#[test]
fn a_session_is_recorded_while_it_runs_and_when_it_ends() {
    let t0 = at("2026-12-11T09:00:00Z");
    let mut h = History::default();
    let id = h.start("web1", t0 + Duration::from_millis(400));
    assert_eq!(h.records().next().unwrap().end, EndReason::Running);
    assert!(h.update_running(t0 + RUNNING_UPDATE));
    assert_eq!(h.records().next().unwrap().duration_secs, 300);
    assert_eq!(
        round_trip(&h).records().next().unwrap().end,
        EndReason::Running
    );
    assert!(h.end(
        id,
        EndReason::RemoteDisconnect,
        t0 + Duration::from_secs(400)
    ));
    let r = h.records().next().unwrap();
    assert_eq!((r.duration_secs, r.end), (400, EndReason::RemoteDisconnect));
    assert!(
        !h.update_running(t0 + Duration::from_mins(15)),
        "ended records are not touched"
    );

    let failed = h.start("db", t0);
    h.end(
        failed,
        EndReason::Failed(Failure::AuthRejected),
        t0 + Duration::from_secs(5),
    );
    assert_eq!(
        h.for_host("db")[0].duration_secs,
        0,
        "failed connections last 0 s"
    );
}

#[test]
fn running_records_left_by_a_crash_end_unexpectedly_at_start() {
    let t0 = at("2026-12-11T09:00:00Z");
    let mut h = History::default();
    h.start("web1", t0);
    h.update_running(t0 + RUNNING_UPDATE);
    let mut next_run = round_trip(&h);
    assert_eq!(next_run.recover(), 1);
    let r = next_run.records().next().unwrap();
    assert_eq!(
        (r.end, r.duration_secs),
        (EndReason::EndedUnexpectedly, 300),
        "last duration kept"
    );
}

#[test]
fn pruning_by_calendar_date_keeps_future_and_running_records() {
    let now = at("2026-12-11T00:30:00Z");
    let mut h = History::default();
    let old = h.start("a", now - Duration::from_secs((KEEP_DAYS + 1) * DAY));
    h.end(old, EndReason::UserClosed, now);
    let edge = h.start("b", at("2026-09-12T23:59:00Z")); // exactly 90 calendar days ago
    h.end(edge, EndReason::UserClosed, now);
    let future = h.start("c", now + Duration::from_secs(30 * DAY)); // clock moved back
    h.end(future, EndReason::UserClosed, now);
    h.start("d", now - Duration::from_secs(200 * DAY)); // still running
    assert!(h.prune(now));
    let hosts: Vec<_> = h.records().map(|r| r.host.as_str()).collect();
    assert_eq!(hosts, ["b", "c", "d"]);
    assert!(!h.prune(now), "nothing more to remove");
}

#[test]
fn orphaned_aliases_expire_after_30_days_and_return_cleanly() {
    let now = at("2026-12-11T00:00:00Z");
    let mut h = History::default();
    for host in ["gone", "back", "here"] {
        let id = h.start(host, now);
        h.end(id, EndReason::UserClosed, now);
    }
    let in_config = |a: &str| a == "here";
    assert!(h.sync_orphans(&in_config, now));
    assert_eq!(h.orphaned_since("gone"), Some(now));
    assert_eq!(h.orphaned_since("here"), None);
    assert!(
        !h.sync_orphans(&in_config, now + Duration::from_secs(DAY)),
        "first time is kept"
    );

    let in_config = |a: &str| a != "gone";
    h.sync_orphans(&in_config, now + Duration::from_secs(DAY));
    assert_eq!(
        h.orphaned_since("back"),
        None,
        "an alias that returns is no longer orphaned"
    );

    assert!(
        !h.prune(now + Duration::from_secs(30 * DAY)),
        "30 days is not yet more than 30"
    );
    assert!(h.prune(now + Duration::from_secs(31 * DAY)));
    assert_eq!(h.for_host("gone").len(), 0);
    assert_eq!(h.orphaned_since("gone"), None);
    assert_eq!(h.for_host("back").len(), 1);
}

#[test]
fn clearing_and_ranking() {
    let t = UNIX_EPOCH + Duration::from_hours(500_000);
    let mut h = History::default();
    for (host, secs) in [("a", 10), ("a", 50), ("b", 20)] {
        let id = h.start(host, t + Duration::from_secs(secs));
        h.end(id, EndReason::UserClosed, t + Duration::from_secs(secs + 1));
    }
    let running = h.start("a", t + Duration::from_secs(60));
    assert_eq!(h.last_connected()["a"], t + Duration::from_secs(60));
    assert_eq!(h.for_host("a").len(), 3);
    h.clear_host("a");
    assert_eq!(h.for_host("a").len(), 1, "the open session's record stays");
    assert!(h.end(running, EndReason::UserClosed, t + Duration::from_secs(90)));
    h.clear_all();
    assert_eq!(h.records().count(), 0);
    assert!(
        !h.end(running, EndReason::UserClosed, t),
        "cleared records are gone"
    );
}
