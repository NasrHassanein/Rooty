//! The metric-kind registry (FR-019, data-model `MetricKind`). Registry order is display
//! order. Adding a metric means adding a variant, its probe keys and its parse/format rules;
//! collection, scheduling and state do not change.

use std::collections::BTreeMap;

/// One collected metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MetricKind {
    /// CPU usage, percent.
    Cpu,
    /// Memory usage, percent.
    Memory,
    /// Root filesystem usage, percent.
    Disk,
    /// Load average over one minute.
    Load,
    /// Uptime in seconds.
    Uptime,
}

/// Every metric in display order.
pub const REGISTRY: [MetricKind; 5] = [
    MetricKind::Cpu,
    MetricKind::Memory,
    MetricKind::Disk,
    MetricKind::Load,
    MetricKind::Uptime,
];

/// The `key=value` lines of a probe's output.
pub type Fields<'a> = BTreeMap<&'a str, &'a str>;

impl MetricKind {
    /// Stable id (probe key and settings name).
    #[must_use]
    pub fn id(self) -> &'static str {
        self.probe_keys()[0]
    }

    /// Keys read from the probe output.
    #[must_use]
    pub fn probe_keys(self) -> &'static [&'static str] {
        match self {
            Self::Cpu => &["cpu_pct"],
            Self::Memory => &["mem_pct"],
            Self::Disk => &["disk_root_pct"],
            Self::Load => &["load_1m"],
            Self::Uptime => &["uptime_secs"],
        }
    }

    /// Whether a threshold applies (CPU, memory and disk only, FR-025).
    #[must_use]
    pub fn threshold_applies(self) -> bool {
        matches!(self, Self::Cpu | Self::Memory | Self::Disk)
    }

    /// Fluent id of the metric's name.
    #[must_use]
    pub fn label_id(self) -> &'static str {
        match self {
            Self::Cpu => "metric-cpu",
            Self::Memory => "metric-memory",
            Self::Disk => "metric-disk",
            Self::Load => "metric-load",
            Self::Uptime => "metric-uptime",
        }
    }

    /// Reads the value from probe fields. A missing or malformed key, or one outside the
    /// metric's range, gives `None`: only this metric is absent.
    #[must_use]
    pub fn parse(self, fields: &Fields<'_>) -> Option<f64> {
        let raw = fields.get(self.probe_keys()[0])?.trim();
        let v: f64 = match self {
            // Integers only.
            Self::Disk | Self::Uptime => f64::from(raw.parse::<u32>().ok()?),
            _ => raw.parse().ok()?,
        };
        let ok = match self {
            Self::Cpu | Self::Memory | Self::Disk => (0.0..=100.0).contains(&v),
            Self::Load | Self::Uptime => v.is_finite() && v >= 0.0,
        };
        ok.then_some(v)
    }

    /// The value as shown: percentages with a number and `%`, load with two decimals,
    /// uptime as days, hours and minutes. `decimal` is the locale's decimal separator.
    #[must_use]
    pub fn format(self, value: f64, decimal: char) -> String {
        let swap = |s: String| s.replace('.', &decimal.to_string());
        match self {
            Self::Cpu | Self::Memory | Self::Disk => format!("{value:.0}%"),
            Self::Load => swap(format!("{value:.2}")),
            Self::Uptime => format_uptime(value),
        }
    }
}

/// `3d 4h`, `4h 12m`, `12m`, `45s`.
#[must_use]
pub fn format_uptime(secs: f64) -> String {
    let total = secs.max(0.0).floor();
    // Lossless: uptimes are far below 2^53 seconds.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let total = total as u64;
    let (d, h, m) = (total / 86_400, total % 86_400 / 3600, total % 3600 / 60);
    if d > 0 {
        format!("{d}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{total}s")
    }
}
