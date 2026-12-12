//! The per-host probe state machine and its snapshot (FR-022, data-model `MetricsSnapshot`).
//!
//! ```text
//! Disabled ──enable──▶ Pending ──probe ok──▶ Ok ──age > 2 × effective interval──▶ Stale
//!                         └──probe fails──▶ Unreachable | AuthRequired | HostKeyUntrusted
//!                                           | HostKeyChanged | Unavailable
//! any failure state ──next probe ok──▶ Ok        any ──disable──▶ Disabled
//! ```
//!
//! Pausing (by the user or by low-power mode) keeps the state and only stops probes.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, SystemTime};

use rooty_settings::settings::Thresholds;

use crate::Mono;
use crate::probe::Outcome;
use crate::registry::MetricKind;
use crate::thresholds::over;

/// Where a host's metrics stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProbeState {
    /// Metrics are off for the host.
    #[default]
    Disabled,
    /// Enabled, no result yet.
    Pending,
    /// The last probe worked and is recent.
    Ok,
    /// The last successful probe is older than twice the effective interval.
    Stale,
    /// The host could not be reached (values, if any, are kept and shown as stale).
    Unreachable,
    /// Keys or the agent were not accepted (background probes never ask, FR-023).
    AuthRequired,
    /// The host key is unknown and probes may not accept it (FR-016a).
    HostKeyUntrusted,
    /// The host key changed: probes stop until the user acts (FR-016b).
    HostKeyChanged,
    /// The host runs something the probe does not support.
    Unavailable,
}

/// Shown next to the metrics when the display is not the normal one (a label, not a state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayLabel {
    /// On battery: intervals are doubled (FR-024a).
    ReducedOnBattery,
    /// The OS low-power mode paused collection (FR-024a).
    PausedLowPower,
    /// The user paused collection (FR-024).
    PausedByUser,
}

impl DisplayLabel {
    /// Fluent id.
    #[must_use]
    pub fn message_id(self) -> &'static str {
        match self {
            Self::ReducedOnBattery => "metrics-label-reduced-on-battery",
            Self::PausedLowPower => "metrics-label-paused-low-power",
            Self::PausedByUser => "metrics-label-paused-by-user",
        }
    }
}

/// A moment, as monotonic time (for rules) and wall-clock time (for display only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    /// Elapsed running time.
    pub mono: Mono,
    /// The clock time.
    pub wall: SystemTime,
}

/// The FR-010b status-summary categories, in health order (FR-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Category {
    /// Host key changed.
    HostKeyChanged,
    /// Unreachable.
    Unreachable,
    /// Above a threshold.
    OverThreshold,
    /// Authentication required or host key not trusted.
    NeedsAttention,
    /// Stale.
    Stale,
    /// OK.
    Ok,
    /// Metrics unavailable.
    Unavailable,
    /// Metrics off (disabled or not yet collected).
    Off,
}

impl Category {
    /// Fluent id of the category's name.
    #[must_use]
    pub fn message_id(self) -> &'static str {
        match self {
            Self::HostKeyChanged => "metrics-summary-host-key-changed",
            Self::Unreachable => "metrics-summary-unreachable",
            Self::OverThreshold => "metrics-summary-over-threshold",
            Self::NeedsAttention => "metrics-summary-needs-attention",
            Self::Stale => "metrics-summary-stale",
            Self::Ok => "metrics-summary-ok",
            Self::Unavailable => "metrics-summary-unavailable",
            Self::Off => "metrics-summary-off",
        }
    }
}

/// One host's metrics as shown.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Snapshot {
    /// Values of the last successful probe; kept while unreachable (shown as stale).
    pub values: BTreeMap<MetricKind, f64>,
    /// The last successful probe.
    pub collected_at: Option<Stamp>,
    /// The last attempt, successful or not.
    pub attempted_at: Option<Stamp>,
    /// Why the last attempt failed.
    pub last_error: Option<String>,
    /// The state.
    pub state: ProbeState,
    over: BTreeSet<MetricKind>,
    /// A display label.
    pub display_label: Option<DisplayLabel>,
}

impl Snapshot {
    /// A host with metrics off.
    #[must_use]
    pub fn disabled() -> Self {
        Self::default()
    }

    /// Metrics were turned on: waiting for the first probe.
    pub fn enable(&mut self) {
        if self.state == ProbeState::Disabled {
            self.state = ProbeState::Pending;
        }
    }

    /// Metrics were turned off: everything is forgotten.
    pub fn disable(&mut self) {
        *self = Self::default();
    }

    /// Takes a probe's result.
    pub fn record(&mut self, outcome: &Outcome, at: Stamp, thresholds: &Thresholds) {
        if self.state == ProbeState::Disabled {
            return;
        }
        self.attempted_at = Some(at);
        match outcome {
            Outcome::Success(values) => {
                self.values = values.clone();
                self.collected_at = Some(at);
                self.last_error = None;
                self.state = ProbeState::Ok;
                self.over = over(values, thresholds);
            }
            Outcome::Failure(f) => {
                self.last_error = Some(f.reason.clone());
                self.state = f.state;
                self.over.clear();
            }
        }
    }

    /// Applies the staleness rule: `Ok` becomes `Stale` when the last success is older than
    /// twice the effective interval, in running time (FR-022).
    pub fn tick(&mut self, now: Mono, effective_interval: Duration) {
        if self.state == ProbeState::Ok
            && let Some(c) = self.collected_at
            && now.saturating_sub(c.mono) > effective_interval * 2
        {
            self.state = ProbeState::Stale;
            self.over.clear();
        }
    }

    /// Re-evaluates the thresholds (settings changed).
    pub fn set_thresholds(&mut self, thresholds: &Thresholds) {
        self.over = if self.state == ProbeState::Ok {
            over(&self.values, thresholds)
        } else {
            BTreeSet::new()
        };
    }

    /// The metrics above their threshold; only while the state is `Ok` (FR-025).
    #[must_use]
    pub fn over_threshold(&self) -> &BTreeSet<MetricKind> {
        &self.over
    }

    /// Time since the last successful probe.
    #[must_use]
    pub fn age(&self, now: Mono) -> Option<Duration> {
        self.collected_at.map(|c| now.saturating_sub(c.mono))
    }

    /// Whether the shown values are old: anything but `Ok` with values on screen.
    #[must_use]
    pub fn values_are_stale(&self) -> bool {
        self.state != ProbeState::Ok && !self.values.is_empty()
    }

    /// Probes for this host are paused until the user acts (changed host key, FR-016b).
    #[must_use]
    pub fn probes_paused(&self) -> bool {
        self.state == ProbeState::HostKeyChanged
    }

    /// The known-hosts file changed or the user chose "check again": probing resumes.
    pub fn check_again(&mut self) {
        if self.state == ProbeState::HostKeyChanged {
            self.state = ProbeState::Pending;
        }
    }

    /// The summary category (FR-010b).
    #[must_use]
    pub fn category(&self) -> Category {
        match self.state {
            ProbeState::HostKeyChanged => Category::HostKeyChanged,
            ProbeState::Unreachable => Category::Unreachable,
            ProbeState::Ok if !self.over.is_empty() => Category::OverThreshold,
            ProbeState::AuthRequired | ProbeState::HostKeyUntrusted => Category::NeedsAttention,
            ProbeState::Stale => Category::Stale,
            ProbeState::Ok => Category::Ok,
            ProbeState::Unavailable => Category::Unavailable,
            ProbeState::Disabled | ProbeState::Pending => Category::Off,
        }
    }

    /// Position in the health order, 1 = most urgent (FR-010).
    #[must_use]
    pub fn health_rank(&self) -> u8 {
        self.category() as u8 + 1
    }
}
