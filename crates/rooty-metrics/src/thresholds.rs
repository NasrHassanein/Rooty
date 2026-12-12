//! Thresholds (FR-025): one per metric (CPU, memory, disk), 50–100 %, set globally and
//! overridden per host. There is no group scope. A metric is over when its value is strictly
//! greater than its threshold, so a threshold of 100 never triggers.

use std::collections::{BTreeMap, BTreeSet};

use rooty_settings::settings::{ThresholdOverrides, Thresholds, limits};

use crate::registry::MetricKind;

/// A threshold outside 50–100.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutOfRange(pub i64);

/// Checks a user-entered threshold.
///
/// # Errors
/// [`OutOfRange`] when it is not within 50–100.
pub fn validate(value: i64) -> Result<u8, OutOfRange> {
    if limits::THRESHOLD.contains(&value) {
        u8::try_from(value).map_err(|_| OutOfRange(value))
    } else {
        Err(OutOfRange(value))
    }
}

/// The thresholds in force for one host: each metric resolves host → global (FR-025).
#[must_use]
pub fn effective(global: &Thresholds, host: &ThresholdOverrides) -> Thresholds {
    Thresholds {
        cpu: host.cpu.unwrap_or(global.cpu),
        memory: host.memory.unwrap_or(global.memory),
        disk: host.disk.unwrap_or(global.disk),
    }
}

/// The threshold of a metric, `None` for metrics without one.
#[must_use]
pub fn of(thresholds: &Thresholds, kind: MetricKind) -> Option<u8> {
    match kind {
        MetricKind::Cpu => Some(thresholds.cpu),
        MetricKind::Memory => Some(thresholds.memory),
        MetricKind::Disk => Some(thresholds.disk),
        MetricKind::Load | MetricKind::Uptime => None,
    }
}

/// The metrics above their threshold: the highlight names exactly these.
#[must_use]
pub fn over(values: &BTreeMap<MetricKind, f64>, thresholds: &Thresholds) -> BTreeSet<MetricKind> {
    values
        .iter()
        .filter(|(k, v)| of(thresholds, **k).is_some_and(|t| **v > f64::from(t)))
        .map(|(k, _)| *k)
        .collect()
}
