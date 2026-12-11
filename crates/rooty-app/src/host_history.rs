//! A host's connection history as shown in host details (FR-017i): newest first, start time
//! in the user's locale and time zone, duration, and how it ended.

use rooty_settings::history::{EndReason, Record};

use crate::i18n::I18n;

/// One shown entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRow {
    /// Start date and time.
    pub started: String,
    /// Duration text (empty for a failed connection).
    pub duration: String,
    /// How it ended.
    pub ended: String,
    /// The session is still open.
    pub running: bool,
}

/// Rows for `records` (already newest first).
#[must_use]
pub fn rows(records: &[&Record], i18n: &I18n) -> Vec<HistoryRow> {
    records
        .iter()
        .map(|r| HistoryRow {
            started: i18n.local_date_time(r.started_at),
            duration: if matches!(r.end, EndReason::Failed(_)) {
                String::new()
            } else {
                duration_text(r.duration_secs, i18n)
            },
            ended: i18n.tr(r.end.message_id(), &[]),
            running: r.end == EndReason::Running,
        })
        .collect()
}

/// "less than a minute", "12 min", "3 h 5 min".
#[must_use]
pub fn duration_text(secs: u64, i18n: &I18n) -> String {
    let minutes = secs / 60;
    i18n.tr(
        "history-duration",
        &[
            ("hours", (minutes / 60).into()),
            ("minutes", (minutes % 60).into()),
        ],
    )
}
