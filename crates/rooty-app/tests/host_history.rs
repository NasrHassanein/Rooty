//! Host details history rows (FR-017i): newest first, local time, duration, how it ended.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rooty_app::host_history::{duration_text, rows};
use rooty_app::i18n::I18n;
use rooty_settings::history::{EndReason, Failure, Record};

fn record(start: u64, secs: u64, end: EndReason) -> Record {
    Record {
        host: "web1".into(),
        started_at: UNIX_EPOCH + Duration::from_secs(start),
        duration_secs: secs,
        end,
    }
}

#[test]
fn durations_read_naturally() {
    let i = I18n::new(Some("en-US")).unwrap();
    assert_eq!(duration_text(0, &i), "less than a minute");
    assert_eq!(duration_text(59, &i), "less than a minute");
    assert_eq!(duration_text(12 * 60 + 5, &i), "12 min");
    assert_eq!(duration_text(3 * 3600 + 5 * 60, &i), "3 h 5 min");
}

#[test]
fn rows_show_how_each_session_ended() {
    let i = I18n::new(Some("en-US")).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let records = [
        record(now, 120, EndReason::Running),
        record(now - 100, 0, EndReason::Failed(Failure::AuthRejected)),
        record(now - 9000, 3700, EndReason::NetworkLost),
    ];
    let refs: Vec<&Record> = records.iter().collect();
    let r = rows(&refs, &i);
    assert!(r[0].running && r[0].duration == "2 min" && r[0].ended == "running");
    assert_eq!(
        (r[1].duration.as_str(), r[1].ended.as_str()),
        ("", "login was rejected")
    );
    assert_eq!(
        (r[2].duration.as_str(), r[2].ended.as_str()),
        ("1 h 1 min", "connection lost")
    );
    assert_ne!(r[2].started, "");
}
