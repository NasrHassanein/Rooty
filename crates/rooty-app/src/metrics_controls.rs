//! The rules behind the metrics controls (FR-018, FR-018a, FR-020, FR-024, FR-025): enabling at
//! global, group and host scope with the 500-host limit, intervals, pause, and thresholds.
//! Every function validates first and changes nothing when it refuses.

use rooty_inventory::tag::persisted_key;
use rooty_metrics::registry::MetricKind;
use rooty_metrics::resolve::{CapExceeded, Change, HostScope, apply, resolve};
use rooty_metrics::thresholds::validate;
use rooty_metrics::{MAX_ENABLED_HOSTS, MIN_INTERVAL_SECS};
use rooty_settings::settings::{GroupMetrics, HostMetrics, MetricsSettings, limits};

/// Where a setting applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// Every host.
    Global,
    /// A group, by `GroupKey::persisted()`.
    Group(String),
    /// One host, by alias.
    Host(String),
}

/// Why a change was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlError {
    /// More than 500 hosts would have metrics on.
    TooManyHosts(CapExceeded),
    /// An interval below 10 s.
    IntervalTooShort,
    /// A threshold outside 50–100.
    ThresholdOutOfRange,
    /// Thresholds exist globally and per host only.
    NoGroupThresholds,
    /// Concurrent probes outside 1–32.
    ProbesOutOfRange,
}

impl ControlError {
    /// Fluent id of the explanation.
    #[must_use]
    pub fn message_id(&self) -> &'static str {
        match self {
            Self::TooManyHosts(_) => "metrics-error-cap",
            Self::IntervalTooShort => "metrics-error-interval",
            Self::ThresholdOutOfRange => "metrics-error-threshold",
            Self::NoGroupThresholds => "metrics-error-group-threshold",
            Self::ProbesOutOfRange => "metrics-error-probes",
        }
    }

    /// Fluent arguments.
    #[must_use]
    pub fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::TooManyHosts(c) => vec![
                ("limit", c.limit.to_string()),
                ("enabled", c.enabled.to_string()),
                ("would_be", c.would_be.to_string()),
            ],
            Self::IntervalTooShort => vec![("min", MIN_INTERVAL_SECS.to_string())],
            Self::ThresholdOutOfRange => vec![
                ("min", limits::THRESHOLD.start().to_string()),
                ("max", limits::THRESHOLD.end().to_string()),
            ],
            Self::ProbesOutOfRange => vec![
                ("min", limits::PROBES.start().to_string()),
                ("max", limits::PROBES.end().to_string()),
            ],
            Self::NoGroupThresholds => Vec::new(),
        }
    }
}

/// The value of the "enabled" choice at one scope, for a menu with a check mark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Follows the scope above.
    Inherit,
    /// Set on.
    On,
    /// Set off.
    Off,
}

impl Choice {
    fn from(v: Option<bool>) -> Self {
        match v {
            None => Self::Inherit,
            Some(true) => Self::On,
            Some(false) => Self::Off,
        }
    }
}

/// What this scope says about `enabled` itself (not what it resolves to).
#[must_use]
pub fn enabled_choice(settings: &MetricsSettings, scope: &Scope) -> Choice {
    Choice::from(match scope {
        Scope::Global => Some(settings.enabled),
        Scope::Group(k) => settings.groups.get(k).and_then(|g| g.enabled),
        Scope::Host(a) => settings.hosts.get(a).and_then(|h| h.enabled),
    })
}

/// Turns metrics on or off at `scope` (`None` clears a group or host override).
///
/// # Errors
/// [`ControlError::TooManyHosts`] when it would put metrics on for more than 500 hosts; the
/// message names the limit and how many are on now, and nothing is applied (FR-018a).
pub fn set_enabled(
    settings: &mut MetricsSettings,
    hosts: &[HostScope],
    scope: &Scope,
    enabled: Option<bool>,
) -> Result<(), ControlError> {
    let change = match scope {
        Scope::Global => Change::Global(enabled.unwrap_or(false)),
        Scope::Group(key) => Change::Group {
            key: key.clone(),
            enabled,
        },
        Scope::Host(alias) => Change::Host {
            alias: alias.clone(),
            enabled,
        },
    };
    apply(settings, hosts, &change).map_err(ControlError::TooManyHosts)
}

/// Sets the refresh interval at `scope` (`None` clears an override).
///
/// # Errors
/// [`ControlError::IntervalTooShort`] below 10 s.
pub fn set_interval(
    settings: &mut MetricsSettings,
    scope: &Scope,
    secs: Option<i64>,
) -> Result<(), ControlError> {
    let value = match secs {
        None => None,
        Some(s) => Some(
            u32::try_from(s)
                .ok()
                .filter(|s| *s >= MIN_INTERVAL_SECS)
                .ok_or(ControlError::IntervalTooShort)?,
        ),
    };
    match scope {
        // The global interval always has a value.
        Scope::Global => settings.interval_secs = value.unwrap_or(60),
        Scope::Group(k) => {
            let g = settings.groups.entry(k.clone()).or_default();
            g.interval_secs = value;
            if *g == GroupMetrics::default() {
                settings.groups.remove(k);
            }
        }
        Scope::Host(a) => {
            let h = settings.hosts.entry(a.clone()).or_default();
            h.interval_secs = value;
            if *h == HostMetrics::default() {
                settings.hosts.remove(a);
            }
        }
    }
    Ok(())
}

/// Pauses or resumes all collection with one action (FR-024).
pub fn set_paused(settings: &mut MetricsSettings, paused: bool) {
    settings.paused = paused;
}

/// Power saving on or off (FR-024a).
pub fn set_power_saving(settings: &mut MetricsSettings, on: bool) {
    settings.power_saving = on;
}

/// How many probes may run at once, 1–32 (FR-023).
///
/// # Errors
/// [`ControlError::ProbesOutOfRange`].
pub fn set_max_probes(settings: &mut MetricsSettings, n: i64) -> Result<(), ControlError> {
    if !limits::PROBES.contains(&n) {
        return Err(ControlError::ProbesOutOfRange);
    }
    settings.max_concurrent_probes =
        u32::try_from(n).map_err(|_| ControlError::ProbesOutOfRange)?;
    Ok(())
}

/// Sets a threshold, 50–100, globally or for one host (`None` clears a host override).
///
/// # Errors
/// [`ControlError::NoGroupThresholds`] at group scope, [`ControlError::ThresholdOutOfRange`]
/// outside 50–100, or when a global threshold is cleared (it must have a value).
pub fn set_threshold(
    settings: &mut MetricsSettings,
    scope: &Scope,
    metric: MetricKind,
    value: Option<i64>,
) -> Result<(), ControlError> {
    if matches!(scope, Scope::Group(_)) {
        return Err(ControlError::NoGroupThresholds);
    }
    let value = match value {
        Some(v) => Some(validate(v).map_err(|_| ControlError::ThresholdOutOfRange)?),
        None if matches!(scope, Scope::Global) => return Err(ControlError::ThresholdOutOfRange),
        None => None,
    };
    match scope {
        Scope::Global => {
            if let Some(v) = value {
                match metric {
                    MetricKind::Cpu => settings.thresholds.cpu = v,
                    MetricKind::Memory => settings.thresholds.memory = v,
                    MetricKind::Disk => settings.thresholds.disk = v,
                    MetricKind::Load | MetricKind::Uptime => {}
                }
            }
        }
        Scope::Host(a) => {
            let h = settings.hosts.entry(a.clone()).or_default();
            match metric {
                MetricKind::Cpu => h.thresholds.cpu = value,
                MetricKind::Memory => h.thresholds.memory = value,
                MetricKind::Disk => h.thresholds.disk = value,
                MetricKind::Load | MetricKind::Uptime => {}
            }
            if *h == HostMetrics::default() {
                settings.hosts.remove(a);
            }
        }
        Scope::Group(_) => {}
    }
    Ok(())
}

/// A tag was renamed (or deleted, `to` = `None`): carries its group overrides along. When the
/// new name already has overrides, those win and the old ones are dropped.
pub fn tag_renamed(settings: &mut MetricsSettings, from_key: &str, to_key: Option<&str>) {
    let from = persisted_key(from_key);
    let Some(old) = settings.groups.remove(&from) else {
        return;
    };
    if let Some(to) = to_key {
        settings.groups.entry(persisted_key(to)).or_insert(old);
    }
}

/// How many hosts have metrics on, and the limit, for the "n of 500" text.
#[must_use]
pub fn usage(settings: &MetricsSettings, hosts: &[HostScope]) -> (usize, usize) {
    let on = hosts
        .iter()
        .filter(|h| resolve(settings, h).enabled)
        .count();
    (on, MAX_ENABLED_HOSTS)
}
