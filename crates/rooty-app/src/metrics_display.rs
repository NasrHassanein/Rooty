//! How metrics read on cards, in list rows, in host details and in the status summary
//! (FR-010b, FR-019a, FR-022, FR-024a). Pure text and numbers; the views only draw them.

use std::time::Duration;

use rooty_metrics::Mono;
use rooty_metrics::registry::{MetricKind, REGISTRY};
use rooty_metrics::state::{Category, ProbeState, Snapshot};
use rooty_settings::settings::ColumnId;

use crate::i18n::I18n;
use crate::metrics_hub::Frame;

/// The dash shown where a value is missing.
pub const NONE: &str = "–";

/// One of the CPU, memory and disk bars on a card.
#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    /// Which metric.
    pub kind: MetricKind,
    /// Its name.
    pub name: String,
    /// The number, `63%`, or a dash.
    pub text: String,
    /// How full the bar is, 0–1.
    pub fraction: f32,
    /// Above its threshold: the bar is highlighted and the name is spoken (FR-025).
    pub over: bool,
}

/// What a card's metric area shows (FR-019a).
#[derive(Debug, Clone, PartialEq)]
pub struct CardMetrics {
    /// CPU, memory and disk, in that order.
    pub bars: Vec<Bar>,
    /// `Load 0.42`.
    pub load: String,
    /// `Up 10 d 0 h`.
    pub uptime: String,
    /// The state label (`OK`, `Stale`, …).
    pub status: String,
    /// `Updated 40 s ago`, once there was a successful probe.
    pub updated: Option<String>,
    /// `Reduced on battery`, `Paused: low-power mode`, `Paused`.
    pub label: Option<String>,
    /// `Over threshold: CPU, disk`, naming the triggering metrics (FR-025).
    pub highlight: Option<String>,
    /// The shown numbers are old (unreachable, stale): drawn dimmed.
    pub dimmed: bool,
    /// Everything a screen reader says for the metric area, in reading order.
    pub spoken: String,
}

fn state_id(state: ProbeState) -> &'static str {
    match state {
        ProbeState::Disabled => "metrics-state-disabled",
        ProbeState::Pending => "metrics-state-pending",
        ProbeState::Ok => "metrics-state-ok",
        ProbeState::Stale => "metrics-state-stale",
        ProbeState::Unreachable => "metrics-state-unreachable",
        ProbeState::AuthRequired => "metrics-state-auth-required",
        ProbeState::HostKeyUntrusted => "metrics-state-host-key-untrusted",
        ProbeState::HostKeyChanged => "metrics-state-host-key-changed",
        ProbeState::Unavailable => "metrics-state-unavailable",
    }
}

/// The state as a word (never colour alone, FR-010b).
#[must_use]
pub fn status_text(snap: &Snapshot, i18n: &I18n) -> String {
    i18n.tr(state_id(snap.state), &[])
}

/// `40 s`, `5 min`, `3 h`, `2 d`.
#[must_use]
pub fn ago_text(age: Duration, i18n: &I18n) -> String {
    let s = age.as_secs();
    let (id, n) = match s {
        0..=59 => ("metrics-ago-seconds", s),
        60..=3599 => ("metrics-ago-minutes", s / 60),
        3600..=86_399 => ("metrics-ago-hours", s / 3600),
        _ => ("metrics-ago-days", s / 86_400),
    };
    i18n.tr_text(id, &[("n", n.to_string())])
}

/// `Updated 40 s ago`.
#[must_use]
pub fn updated_text(age: Duration, i18n: &I18n) -> String {
    i18n.tr_text("metrics-updated", &[("ago", ago_text(age, i18n))])
}

/// Uptime as days and hours, hours and minutes, minutes, or seconds.
#[must_use]
pub fn uptime_text(secs: f64, i18n: &I18n) -> String {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let total = secs.max(0.0).floor() as u64;
    let (d, h, m) = (total / 86_400, total % 86_400 / 3600, total % 3600 / 60);
    let args = |pairs: &[(&'static str, u64)]| -> Vec<(&'static str, String)> {
        pairs.iter().map(|(k, v)| (*k, v.to_string())).collect()
    };
    if d > 0 {
        i18n.tr_text("metrics-uptime-days", &args(&[("d", d), ("h", h)]))
    } else if h > 0 {
        i18n.tr_text("metrics-uptime-hours", &args(&[("h", h), ("m", m)]))
    } else if m > 0 {
        i18n.tr_text("metrics-uptime-minutes", &args(&[("m", m)]))
    } else {
        i18n.tr_text("metrics-uptime-seconds", &args(&[("s", total)]))
    }
}

/// One value as shown: `63%`, `0.42`, `10 d 0 h`, or a dash when the probe gave none.
#[must_use]
pub fn value_text(snap: &Snapshot, kind: MetricKind, i18n: &I18n) -> String {
    let Some(v) = snap.values.get(&kind).copied() else {
        return NONE.to_owned();
    };
    match kind {
        MetricKind::Cpu | MetricKind::Memory | MetricKind::Disk => {
            i18n.tr_text("metrics-percent", &[("n", format!("{:.0}", v.round()))])
        }
        MetricKind::Load => i18n.decimal(v, 2),
        MetricKind::Uptime => uptime_text(v, i18n),
    }
}

fn names(snap: &Snapshot, i18n: &I18n) -> String {
    snap.over_threshold()
        .iter()
        .map(|k| i18n.tr(k.label_id(), &[]))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The label for a paused or reduced display, if any.
#[must_use]
pub fn label_text(snap: &Snapshot, i18n: &I18n) -> Option<String> {
    snap.display_label.map(|l| i18n.tr(l.message_id(), &[]))
}

/// A card's metric area; `None` when metrics are off for the host.
#[must_use]
pub fn card_metrics(snap: &Snapshot, now: Mono, i18n: &I18n) -> Option<CardMetrics> {
    if snap.state == ProbeState::Disabled {
        return None;
    }
    let bars: Vec<Bar> = [MetricKind::Cpu, MetricKind::Memory, MetricKind::Disk]
        .into_iter()
        .map(|kind| {
            let value = snap.values.get(&kind).copied();
            #[allow(clippy::cast_possible_truncation)]
            let fraction = value.map_or(0.0, |v| (v / 100.0).clamp(0.0, 1.0)) as f32;
            Bar {
                kind,
                name: i18n.tr(kind.label_id(), &[]),
                text: value_text(snap, kind, i18n),
                fraction,
                over: snap.over_threshold().contains(&kind),
            }
        })
        .collect();
    let load = i18n.tr_text(
        "metrics-load",
        &[("value", value_text(snap, MetricKind::Load, i18n))],
    );
    let uptime = i18n.tr_text(
        "metrics-uptime",
        &[("value", value_text(snap, MetricKind::Uptime, i18n))],
    );
    let status = status_text(snap, i18n);
    let updated = snap.age(now).map(|a| updated_text(a, i18n));
    let label = label_text(snap, i18n);
    let highlight = (!snap.over_threshold().is_empty())
        .then(|| i18n.tr_text("metrics-over-threshold", &[("metrics", names(snap, i18n))]));
    let mut spoken = vec![status.clone()];
    spoken.extend(bars.iter().map(|b| format!("{} {}", b.name, b.text)));
    spoken.push(load.clone());
    spoken.push(uptime.clone());
    spoken.extend(highlight.clone());
    spoken.extend(updated.clone());
    spoken.extend(label.clone());
    Some(CardMetrics {
        bars,
        load,
        uptime,
        status,
        updated,
        label,
        highlight,
        dimmed: snap.values_are_stale(),
        spoken: spoken.join(", "),
    })
}

/// The text of one list cell for a metric column; empty when metrics are off for the host.
/// `Status` returns only the metric state; the caller joins it with the host-key marker.
#[must_use]
pub fn cell_text(snap: Option<&Snapshot>, column: ColumnId, now: Mono, i18n: &I18n) -> String {
    let Some(snap) = snap.filter(|s| s.state != ProbeState::Disabled) else {
        return String::new();
    };
    match column {
        ColumnId::Cpu => value_text(snap, MetricKind::Cpu, i18n),
        ColumnId::Memory => value_text(snap, MetricKind::Memory, i18n),
        ColumnId::Disk => value_text(snap, MetricKind::Disk, i18n),
        ColumnId::Load => value_text(snap, MetricKind::Load, i18n),
        ColumnId::Uptime => value_text(snap, MetricKind::Uptime, i18n),
        ColumnId::Updated => snap
            .age(now)
            .map_or_else(|| NONE.to_owned(), |a| ago_text(a, i18n)),
        ColumnId::Status => {
            let mut text = status_text(snap, i18n);
            if let Some(over) = (!snap.over_threshold().is_empty()).then(|| names(snap, i18n)) {
                text = i18n.tr_text("metrics-over-threshold", &[("metrics", over)]);
            }
            text
        }
        _ => String::new(),
    }
}

/// A labelled line of the host details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailRow {
    /// Fluent id of the label.
    pub label_id: &'static str,
    /// Value.
    pub value: String,
}

/// Everything known about a host's metrics, for host details (FR-019a): all values, the last
/// update and attempt, and the last error.
#[must_use]
pub fn details_rows(snap: &Snapshot, now: Mono, i18n: &I18n) -> Vec<DetailRow> {
    if snap.state == ProbeState::Disabled {
        return Vec::new();
    }
    let row = |label_id, value: String| DetailRow { label_id, value };
    let mut out = vec![row("details-metrics-state", status_text(snap, i18n))];
    out.extend(label_text(snap, i18n).map(|l| row("details-metrics-mode", l)));
    for kind in REGISTRY {
        let id = match kind {
            MetricKind::Cpu => "details-metrics-cpu",
            MetricKind::Memory => "details-metrics-memory",
            MetricKind::Disk => "details-metrics-disk",
            MetricKind::Load => "details-metrics-load",
            MetricKind::Uptime => "details-metrics-uptime",
        };
        out.push(row(id, value_text(snap, kind, i18n)));
    }
    if !snap.over_threshold().is_empty() {
        out.push(row("details-metrics-over", names(snap, i18n)));
    }
    if let Some(c) = snap.collected_at {
        let ago = snap.age(now).map(|a| updated_text(a, i18n));
        let when = i18n.local_date_time(c.wall);
        out.push(row(
            "details-metrics-collected",
            ago.map_or_else(|| when.clone(), |a| format!("{when} ({a})")),
        ));
    }
    if let Some(a) = snap.attempted_at {
        out.push(row(
            "details-metrics-attempted",
            i18n.local_date_time(a.wall),
        ));
    }
    if let Some(e) = &snap.last_error {
        out.push(row("details-metrics-error", e.clone()));
    }
    out
}

/// The status summary the "announce summary" action speaks (FR-010b): how many hosts are in
/// each category, most urgent first, and which hosts need attention.
#[must_use]
pub fn summary_text(frame: &Frame, i18n: &I18n) -> String {
    let counts = frame.counts();
    if frame.snapshots.is_empty() {
        return i18n.tr("metrics-summary-none", &[]);
    }
    let parts: Vec<String> = counts
        .iter()
        .map(|(c, n)| i18n.tr_text(c.message_id(), &[("count", n.to_string())]))
        .collect();
    let mut text = i18n.tr_text(
        "metrics-summary",
        &[
            ("total", frame.snapshots.len().to_string()),
            ("parts", parts.join(", ")),
        ],
    );
    let urgent: Vec<&str> = frame
        .snapshots
        .iter()
        .filter(|(_, s)| s.category() < Category::Stale)
        .map(|(a, _)| a.as_str())
        .collect();
    if !urgent.is_empty() {
        text.push(' ');
        text.push_str(&i18n.tr_text(
            "metrics-summary-attention",
            &[
                ("count", urgent.len().to_string()),
                ("hosts", urgent.join(", ")),
            ],
        ));
    }
    text
}
