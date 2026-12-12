//! The running metrics: which hosts are probed, their snapshots, and what the scheduler
//! decides (FR-018–FR-025). Everything here is free of GPUI and of I/O: the root view asks
//! [`MetricsHub::due`] what to start, runs the probes in the background and reports each result
//! to [`MetricsHub::complete`].

use std::collections::BTreeMap;
use std::time::SystemTime;

use rooty_inventory::sort::{Health, HealthClass};
use rooty_metrics::Mono;
use rooty_metrics::probe::Outcome;
use rooty_metrics::registry::MetricKind;
use rooty_metrics::resolve::{HostScope, plan};
use rooty_metrics::scheduler::{Config, PowerState, Scheduler, StretchNotice};
use rooty_metrics::state::{Category, ProbeState, Snapshot, Stamp};
use rooty_settings::settings::{ColumnId, MetricsSettings, Thresholds};

/// What the views read: every enabled host's snapshot at one moment of running time.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frame {
    /// Snapshots of the hosts with metrics on.
    pub snapshots: BTreeMap<String, Snapshot>,
    /// Running time of this frame, for "updated 40 s ago".
    pub now: Mono,
}

impl Frame {
    /// Whether metrics are on for `alias`.
    #[must_use]
    pub fn is_on(&self, alias: &str) -> bool {
        self.snapshots.contains_key(alias)
    }

    /// The snapshot of `alias`, if metrics are on.
    #[must_use]
    pub fn get(&self, alias: &str) -> Option<&Snapshot> {
        self.snapshots.get(alias)
    }

    /// Health for sorting (FR-010).
    #[must_use]
    pub fn health(&self, alias: &str) -> Health {
        let Some(s) = self.get(alias) else {
            return Health::OFF;
        };
        let class = match s.category() {
            Category::HostKeyChanged => HealthClass::KeyChanged,
            Category::Unreachable => HealthClass::Unreachable,
            Category::OverThreshold => HealthClass::OverThreshold,
            Category::NeedsAttention => HealthClass::NeedsAttention,
            Category::Stale => HealthClass::Stale,
            Category::Ok => HealthClass::Ok,
            Category::Unavailable => HealthClass::Unavailable,
            Category::Off => HealthClass::Off,
        };
        let usage = [MetricKind::Cpu, MetricKind::Memory, MetricKind::Disk]
            .iter()
            .filter_map(|k| s.values.get(k).copied())
            .reduce(f64::max);
        Health {
            class,
            usage_pct: usage,
        }
    }

    /// The value a metric column sorts by; `None` = nothing to show.
    #[must_use]
    pub fn metric(&self, alias: &str, column: ColumnId) -> Option<f64> {
        let s = self.get(alias)?;
        let kind = match column {
            ColumnId::Cpu => MetricKind::Cpu,
            ColumnId::Memory => MetricKind::Memory,
            ColumnId::Disk => MetricKind::Disk,
            ColumnId::Load => MetricKind::Load,
            ColumnId::Uptime => MetricKind::Uptime,
            // Most recently updated first when ascending.
            ColumnId::Updated => return s.age(self.now).map(|a| a.as_secs_f64()),
            _ => return None,
        };
        s.values.get(&kind).copied()
    }

    /// How many hosts are in each summary category (FR-010b).
    #[must_use]
    pub fn counts(&self) -> BTreeMap<Category, usize> {
        let mut out = BTreeMap::new();
        for s in self.snapshots.values() {
            *out.entry(s.category()).or_insert(0) += 1;
        }
        out
    }
}

/// The scheduler plus every host's snapshot.
#[derive(Debug)]
pub struct MetricsHub {
    scheduler: Scheduler,
    snapshots: BTreeMap<String, Snapshot>,
    thresholds: BTreeMap<String, Thresholds>,
    truncated: bool,
}

impl Default for MetricsHub {
    fn default() -> Self {
        Self::new()
    }
}

impl MetricsHub {
    /// A hub with nothing enabled.
    #[must_use]
    pub fn new() -> Self {
        Self {
            scheduler: Scheduler::new(Config::default()),
            snapshots: BTreeMap::new(),
            thresholds: BTreeMap::new(),
            truncated: false,
        }
    }

    /// Takes the settings, the hosts and the power state: hosts that became enabled start as
    /// pending, hosts that were switched off are forgotten, thresholds and labels follow.
    pub fn apply(
        &mut self,
        now: Mono,
        settings: &MetricsSettings,
        hosts: &[HostScope],
        power: PowerState,
    ) {
        let planned = plan(settings, hosts);
        self.truncated = planned.truncated;
        self.scheduler.set_config(
            now,
            Config {
                paused: settings.paused,
                power_saving: settings.power_saving,
                max_concurrent: settings.max_concurrent_probes.max(1) as usize,
                power,
            },
        );
        self.scheduler.set_hosts(now, &planned.hosts);
        self.snapshots
            .retain(|a, _| planned.hosts.iter().any(|h| &h.alias == a));
        self.thresholds.clear();
        let label = self.scheduler.config().label();
        for h in &planned.hosts {
            let snap = self.snapshots.entry(h.alias.clone()).or_default();
            snap.enable();
            snap.set_thresholds(&h.thresholds);
            snap.display_label = label;
            self.thresholds.insert(h.alias.clone(), h.thresholds);
        }
    }

    /// Call about once a second. Applies the stale rule and returns the hosts to probe now.
    pub fn due(&mut self, now: Mono, wall: SystemTime) -> Vec<String> {
        self.scheduler.tick(now, wall);
        for (alias, snap) in &mut self.snapshots {
            if let Some(interval) = self.scheduler.effective_interval(alias) {
                snap.tick(now, interval);
            }
        }
        let mut out = Vec::new();
        for alias in self.scheduler.due(now) {
            let paused = self
                .snapshots
                .get(&alias)
                .is_some_and(Snapshot::probes_paused);
            if paused {
                // A changed host key stops probing until the user acts (FR-016b).
                self.scheduler.finished(&alias, now);
            } else {
                out.push(alias);
            }
        }
        out
    }

    /// A probe ended.
    pub fn complete(&mut self, alias: &str, outcome: &Outcome, now: Mono, wall: SystemTime) {
        if let Some(snap) = self.snapshots.get_mut(alias) {
            let t = self.thresholds.get(alias).copied().unwrap_or_default();
            snap.record(outcome, Stamp { mono: now, wall }, &t);
        }
        self.scheduler.finished(alias, now);
    }

    /// The known-hosts file changed, or the user chose "check again" (FR-016b).
    pub fn check_again(&mut self, alias: &str) {
        if let Some(s) = self.snapshots.get_mut(alias) {
            s.check_again();
        }
    }

    /// Hosts whose key changed, sorted (the one notice lists them all).
    #[must_use]
    pub fn host_key_changed(&self) -> Vec<String> {
        self.snapshots
            .iter()
            .filter(|(_, s)| s.state == ProbeState::HostKeyChanged)
            .map(|(a, _)| a.clone())
            .collect()
    }

    /// The notice "metrics slowed down", while it applies (FR-023a).
    #[must_use]
    pub fn stretch_notice(&self) -> Option<StretchNotice> {
        self.scheduler.notice()
    }

    /// More than 500 hosts are enabled in the file: the rest are not probed.
    #[must_use]
    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Whether any probe is due soon; the caller can sleep until then.
    #[must_use]
    pub fn next_wake(&self, now: Mono) -> Option<Mono> {
        self.scheduler.next_wake(now)
    }

    /// The effective interval of a host (staleness and "refreshes every" text).
    #[must_use]
    pub fn effective_interval(&self, alias: &str) -> Option<std::time::Duration> {
        self.scheduler.effective_interval(alias)
    }

    /// What the views draw now.
    #[must_use]
    pub fn frame(&self, now: Mono) -> Frame {
        Frame {
            snapshots: self.snapshots.clone(),
            now,
        }
    }
}
