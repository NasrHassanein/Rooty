//! The app's history store: sessions left running are recovered at load, records are saved
//! as sessions start and end, and the recency map ranks search ties (FR-009, FR-017i; R33).
#![allow(clippy::unwrap_used)]

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rooty_app::history_store::HistoryStore;
use rooty_settings::history::{EndReason, Failure};

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

#[test]
fn sessions_are_recorded_and_recovered() {
    let dir = tempfile::tempdir().unwrap();
    let now = SystemTime::now();
    let mut store = HistoryStore::load(dir.path(), now);
    let web = store.start("web1", now - Duration::from_secs(600));
    let db = store.start("db1", now - Duration::from_secs(60));
    store.end(db, EndReason::Failed(Failure::Unreachable), now);
    assert!(!store.is_dirty(), "written straight away");
    let recency = store.recency();
    assert!(
        recency["db1"] > recency["web1"],
        "newer connection ranks first"
    );
    let _ = web;
    // Rooty stops while web1 runs: at the next start it ended unexpectedly.
    let store = HistoryStore::load(dir.path(), now);
    let web1 = store.for_host("web1");
    assert_eq!(web1.len(), 1);
    assert_eq!(web1[0].end, EndReason::EndedUnexpectedly);
    assert_eq!(
        store.for_host("db1")[0].end,
        EndReason::Failed(Failure::Unreachable)
    );
    let text = std::fs::read_to_string(dir.path().join("history.toml")).unwrap();
    assert!(
        text.contains("ended_unexpectedly"),
        "recovery is saved: {text}"
    );
}

#[test]
fn old_records_are_pruned_at_load() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = HistoryStore::load(dir.path(), at(1_000_000_000));
    let id = store.start("old", at(1_000_000_000));
    store.end(id, EndReason::UserClosed, at(1_000_000_100));
    let later = at(1_000_000_000) + Duration::from_hours(91 * 24);
    let store = HistoryStore::load(dir.path(), later);
    assert_eq!(store.for_host("old").len(), 0, "older than 90 days");
    assert_eq!(store.recency().len(), 0);
}
