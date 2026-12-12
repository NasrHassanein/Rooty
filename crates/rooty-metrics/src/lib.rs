//! Live server metrics (FR-018–FR-025): the metric registry and probe output parser, the probe
//! runner and its result classification, the per-host state machine, thresholds, setting
//! resolution with the 500-host cap, and the scheduler.
//!
//! Everything except [`probe::run`] is pure: time is passed in as a monotonic [`Mono`], so the
//! staleness and scheduling rules are tested without sleeping.
#![deny(missing_docs)]

use std::time::Duration;

pub mod parse;
pub mod probe;
pub mod registry;
pub mod resolve;
pub mod scheduler;
pub mod state;
pub mod thresholds;

/// Elapsed running time since the app started (monotonic; never changed by clock changes,
/// FR-022). Callers measure it with `Instant`.
pub type Mono = Duration;

/// Metrics may be enabled for at most this many hosts at once (FR-018a).
pub const MAX_ENABLED_HOSTS: usize = 500;
/// Shortest refresh interval in seconds (FR-020).
pub const MIN_INTERVAL_SECS: u32 = 10;
