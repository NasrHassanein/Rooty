//! The probe scheduler (FR-018, FR-020, FR-023, FR-023a, FR-024, FR-024a), as a pure state
//! machine driven by monotonic time: the caller asks [`Scheduler::due`] what to start, reports
//! [`Scheduler::finished`], and sleeps until [`Scheduler::next_wake`].
//!
//! * Probes are spread evenly over the interval; hosts enabled together are staggered.
//! * At most `max_concurrent` run at once, and never two for one host.
//! * When the enabled hosts cannot all be probed within their interval, every interval is
//!   lengthened by one common factor ("stretch") and a notice reports it; the factor falls
//!   back to 1 by itself once the load allows.
//! * On battery (with power saving on) intervals double; in low-power mode nothing runs.
//! * After a long gap (the computer slept) or after a pause, overdue slots are dropped and
//!   re-spread, so there is no burst.

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use crate::Mono;
use crate::resolve::HostPlan;
use crate::state::DisplayLabel;

/// What the probe takes when nothing has been measured yet (the script sleeps a second).
const INITIAL_PROBE_TIME: Duration = Duration::from_secs(2);
/// A probe still "running" after this long is considered lost (the runner stops at 15 s).
const LOST_AFTER: Duration = Duration::from_secs(30);

/// Power state as the OS reports it (`rooty-app::power`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PowerState {
    /// Running on battery.
    pub on_battery: bool,
    /// The OS low-power or battery-saver mode is on.
    pub low_power: bool,
}

/// Scheduler settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// All probing paused by the user (FR-024).
    pub paused: bool,
    /// Slow down on battery and pause in low-power mode (FR-024a).
    pub power_saving: bool,
    /// Most probes at once (1–32, FR-023).
    pub max_concurrent: usize,
    /// The OS power state.
    pub power: PowerState,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            paused: false,
            power_saving: true,
            max_concurrent: 8,
            power: PowerState::default(),
        }
    }
}

impl Config {
    fn low_power_pause(&self) -> bool {
        self.power_saving && self.power.low_power
    }

    fn battery_factor(&self) -> u32 {
        if self.power_saving && self.power.on_battery {
            2
        } else {
            1
        }
    }

    /// Nothing is probed.
    #[must_use]
    pub fn halted(&self) -> bool {
        self.paused || self.low_power_pause()
    }

    /// The label to show (FR-024, FR-024a).
    #[must_use]
    pub fn label(&self) -> Option<DisplayLabel> {
        if self.paused {
            Some(DisplayLabel::PausedByUser)
        } else if self.low_power_pause() {
            Some(DisplayLabel::PausedLowPower)
        } else if self.battery_factor() > 1 {
            Some(DisplayLabel::ReducedOnBattery)
        } else {
            None
        }
    }
}

/// The notice "metrics slowed down" (FR-023a): configured and actual interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StretchNotice {
    /// The shortest configured interval, in seconds.
    pub configured_secs: u64,
    /// What it became, in seconds.
    pub actual_secs: u64,
}

#[derive(Debug, Clone)]
struct Slot {
    configured: Duration,
    next_due: Mono,
    running_since: Option<Mono>,
}

/// The scheduler.
#[derive(Debug, Clone)]
pub struct Scheduler {
    config: Config,
    hosts: BTreeMap<String, Slot>,
    last_tick: Option<(Mono, SystemTime)>,
    /// Average probe duration (smoothed).
    probe_time: Duration,
    /// Common interval multiplier, in tenths (10 = no stretching).
    stretch_tenths: u32,
}

impl Scheduler {
    /// A scheduler with no hosts.
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self {
            config,
            hosts: BTreeMap::new(),
            last_tick: None,
            probe_time: INITIAL_PROBE_TIME,
            stretch_tenths: 10,
        }
    }

    /// The settings in force.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// Hosts being probed.
    #[must_use]
    pub fn host_count(&self) -> usize {
        self.hosts.len()
    }

    /// Replaces the settings. Resuming (unpaused, plugged in, out of low-power mode) re-spreads
    /// the slots that passed meanwhile, so collection restarts without a burst.
    pub fn set_config(&mut self, now: Mono, config: Config) {
        let was_halted = self.config.halted();
        self.config = config;
        if was_halted && !config.halted() {
            self.respread(now);
        }
        self.clamp(now);
        self.restretch();
    }

    /// Replaces the set of hosts to probe. New hosts are staggered across their interval (the
    /// first at once); known hosts keep their slot; hosts that left are forgotten.
    pub fn set_hosts(&mut self, now: Mono, plan: &[HostPlan]) {
        self.hosts.retain(|a, _| plan.iter().any(|p| &p.alias == a));
        let mut new: Vec<&HostPlan> = plan
            .iter()
            .filter(|p| !self.hosts.contains_key(&p.alias))
            .collect();
        new.sort_by(|a, b| a.alias.cmp(&b.alias));
        let n = u32::try_from(new.len()).unwrap_or(u32::MAX).max(1);
        for (k, p) in new.iter().enumerate() {
            let k = u32::try_from(k).unwrap_or(u32::MAX);
            let offset = p.interval * k / n;
            self.hosts.insert(
                p.alias.clone(),
                Slot {
                    configured: p.interval,
                    next_due: now + offset,
                    running_since: None,
                },
            );
        }
        for p in plan {
            if let Some(s) = self.hosts.get_mut(&p.alias) {
                s.configured = p.interval;
            }
        }
        self.clamp(now);
        self.restretch();
    }

    /// Call with the current times at least once per interval. After a gap of more than twice
    /// the shortest interval (the computer slept) overdue slots are dropped and re-spread.
    pub fn tick(&mut self, now: Mono, wall: SystemTime) {
        if let Some((m, w)) = self.last_tick {
            let gap = now
                .saturating_sub(m)
                .max(wall.duration_since(w).unwrap_or_default());
            if let Some(shortest) = self.shortest_effective()
                && gap > shortest * 2
            {
                self.respread(now);
            }
        }
        self.last_tick = Some((now, wall));
    }

    /// Hosts whose probe should start now (marked running until [`Self::finished`]).
    pub fn due(&mut self, now: Mono) -> Vec<String> {
        if self.config.halted() {
            return Vec::new();
        }
        let running = self
            .hosts
            .values()
            .filter(|s| Self::is_running(s, now))
            .count();
        let room = self.config.max_concurrent.saturating_sub(running);
        let mut ready: Vec<(&String, Mono)> = self
            .hosts
            .iter()
            .filter(|(_, s)| !Self::is_running(s, now) && s.next_due <= now)
            .map(|(a, s)| (a, s.next_due))
            .collect();
        ready.sort_by_key(|(a, due)| (*due, (*a).clone()));
        let picked: Vec<String> = ready
            .into_iter()
            .take(room)
            .map(|(a, _)| a.clone())
            .collect();
        for a in &picked {
            if let Some(s) = self.hosts.get_mut(a) {
                s.running_since = Some(now);
            }
        }
        picked
    }

    fn is_running(s: &Slot, now: Mono) -> bool {
        s.running_since
            .is_some_and(|t| now.saturating_sub(t) < LOST_AFTER)
    }

    /// A probe ended (any outcome). The next slot is one effective interval after this one;
    /// when the host fell behind, slots are skipped rather than made up.
    pub fn finished(&mut self, alias: &str, now: Mono) {
        let Some(s) = self.hosts.get(alias) else {
            return;
        };
        if let Some(t) = s.running_since {
            let took = now.saturating_sub(t).min(LOST_AFTER);
            // Smoothed, so one slow host does not stretch everyone for long.
            self.probe_time = (self.probe_time * 7 + took * 3) / 10;
        }
        let eff = self.effective(s.configured);
        if let Some(s) = self.hosts.get_mut(alias) {
            s.running_since = None;
            let next = s.next_due + eff;
            s.next_due = if next > now { next } else { now + eff };
        }
        self.restretch();
    }

    /// When to look again: the earliest slot that is not running. `None` while halted.
    #[must_use]
    pub fn next_wake(&self, now: Mono) -> Option<Mono> {
        if self.config.halted() {
            return None;
        }
        self.hosts
            .values()
            .filter(|s| !Self::is_running(s, now))
            .map(|s| s.next_due)
            .min()
    }

    /// A host's effective interval: configured × battery factor × stretch (FR-024a, FR-023a).
    /// Staleness is judged against this.
    #[must_use]
    pub fn effective_interval(&self, alias: &str) -> Option<Duration> {
        self.hosts.get(alias).map(|s| self.effective(s.configured))
    }

    fn effective(&self, configured: Duration) -> Duration {
        configured * self.config.battery_factor() * self.stretch_tenths / 10
    }

    fn shortest_effective(&self) -> Option<Duration> {
        self.hosts
            .values()
            .map(|s| self.effective(s.configured))
            .min()
    }

    /// The common interval multiplier (1.0 = not stretched).
    #[must_use]
    pub fn stretch(&self) -> f64 {
        f64::from(self.stretch_tenths) / 10.0
    }

    /// Set while the intervals are stretched.
    #[must_use]
    pub fn notice(&self) -> Option<StretchNotice> {
        if self.stretch_tenths <= 10 {
            return None;
        }
        let shortest = self
            .hosts
            .values()
            .map(|s| s.configured * self.config.battery_factor())
            .min()?;
        Some(StretchNotice {
            configured_secs: shortest.as_secs(),
            actual_secs: (shortest * self.stretch_tenths / 10).as_secs(),
        })
    }

    /// Recomputes the stretch: the probes in flight on average (sum of probe time over
    /// interval) must fit in the concurrency limit.
    fn restretch(&mut self) {
        let load: f64 = self
            .hosts
            .values()
            .map(|s| {
                self.probe_time.as_secs_f64()
                    / (s.configured * self.config.battery_factor()).as_secs_f64()
            })
            .sum();
        #[allow(clippy::cast_precision_loss)]
        let capacity = self.config.max_concurrent.max(1) as f64;
        let factor = (load / capacity).max(1.0);
        // Rounded up to a tenth; the tiny subtraction keeps exact tenths from rounding up.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let tenths = ((factor * 10.0) - 1e-9).ceil().clamp(10.0, 10_000.0) as u32;
        self.stretch_tenths = tenths;
    }

    /// No slot is later than one effective interval away (an interval shortened by the user
    /// must take effect at once).
    fn clamp(&mut self, now: Mono) {
        let limits: Vec<(String, Duration)> = self
            .hosts
            .iter()
            .map(|(a, s)| (a.clone(), self.effective(s.configured)))
            .collect();
        for (a, eff) in limits {
            if let Some(s) = self.hosts.get_mut(&a) {
                s.next_due = s.next_due.min(now + eff);
            }
        }
    }

    /// Gives the overdue, idle hosts fresh slots spread across the next interval.
    fn respread(&mut self, now: Mono) {
        let mut overdue: Vec<(Mono, String)> = self
            .hosts
            .iter()
            .filter(|(_, s)| !Self::is_running(s, now) && s.next_due <= now)
            .map(|(a, s)| (s.next_due, a.clone()))
            .collect();
        overdue.sort();
        let n = u32::try_from(overdue.len()).unwrap_or(u32::MAX).max(1);
        for (k, (_, alias)) in overdue.into_iter().enumerate() {
            let k = u32::try_from(k).unwrap_or(u32::MAX);
            let eff = self.effective_interval(&alias).unwrap_or_default();
            if let Some(s) = self.hosts.get_mut(&alias) {
                s.next_due = now + eff * k / n;
            }
        }
    }
}
