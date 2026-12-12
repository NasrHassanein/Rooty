//! Resolving metrics settings for a host and enforcing the 500-host limit (FR-018, FR-018a,
//! FR-020, FR-025). Each field resolves host → most specific group → global; thresholds
//! resolve host → global only (no group scope).

use std::time::Duration;

use rooty_settings::settings::{GroupMetrics, HostMetrics, MetricsSettings, Thresholds};

use crate::thresholds::effective;
use crate::{MAX_ENABLED_HOSTS, MIN_INTERVAL_SECS};

/// A host as the settings see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostScope {
    /// The `Host` alias (the settings key).
    pub alias: String,
    /// The persisted keys of the groups the host is in, most specific first: the domain
    /// group, then its tag groups in tag order (`GroupKey::persisted()`).
    pub groups: Vec<String>,
}

/// What applies to one host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostPlan {
    /// The alias.
    pub alias: String,
    /// Metrics are on.
    pub enabled: bool,
    /// The configured interval (at least 10 s).
    pub interval: Duration,
    /// The thresholds in force.
    pub thresholds: Thresholds,
}

fn group_of<'a>(
    s: &'a MetricsSettings,
    host: &HostScope,
) -> impl Iterator<Item = &'a GroupMetrics> {
    host.groups.iter().filter_map(|k| s.groups.get(k.as_str()))
}

/// Resolves a host's settings.
#[must_use]
pub fn resolve(settings: &MetricsSettings, host: &HostScope) -> HostPlan {
    let own: Option<&HostMetrics> = settings.hosts.get(&host.alias);
    let enabled = own
        .and_then(|h| h.enabled)
        .or_else(|| group_of(settings, host).find_map(|g| g.enabled))
        .unwrap_or(settings.enabled);
    let secs = own
        .and_then(|h| h.interval_secs)
        .or_else(|| group_of(settings, host).find_map(|g| g.interval_secs))
        .unwrap_or(settings.interval_secs)
        .max(MIN_INTERVAL_SECS);
    HostPlan {
        alias: host.alias.clone(),
        enabled,
        interval: Duration::from_secs(u64::from(secs)),
        thresholds: own.map_or(settings.thresholds, |h| {
            effective(&settings.thresholds, &h.thresholds)
        }),
    }
}

/// How many of `hosts` have metrics on.
#[must_use]
pub fn enabled_count(settings: &MetricsSettings, hosts: &[HostScope]) -> usize {
    hosts
        .iter()
        .filter(|h| resolve(settings, h).enabled)
        .count()
}

/// The hosts to probe, sorted by alias and never more than 500 (FR-018a). `truncated` is set
/// when the settings enable more (for example after a hand edit); the rest are left out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    /// Hosts to probe.
    pub hosts: Vec<HostPlan>,
    /// More than 500 hosts were enabled.
    pub truncated: bool,
}

/// Plans the probing of `hosts`.
#[must_use]
pub fn plan(settings: &MetricsSettings, hosts: &[HostScope]) -> Plan {
    let mut on: Vec<HostPlan> = hosts
        .iter()
        .map(|h| resolve(settings, h))
        .filter(|p| p.enabled)
        .collect();
    on.sort_by(|a, b| a.alias.cmp(&b.alias));
    let truncated = on.len() > MAX_ENABLED_HOSTS;
    on.truncate(MAX_ENABLED_HOSTS);
    Plan {
        hosts: on,
        truncated,
    }
}

/// A change of the `enabled` setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The global default.
    Global(bool),
    /// A group's override (`None` clears it).
    Group {
        /// `GroupKey::persisted()`.
        key: String,
        /// The new override.
        enabled: Option<bool>,
    },
    /// A host's override (`None` clears it).
    Host {
        /// The alias.
        alias: String,
        /// The new override.
        enabled: Option<bool>,
    },
}

/// The limit was hit (FR-018a): the message names the limit and how many are on now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapExceeded {
    /// The limit (500).
    pub limit: usize,
    /// Hosts with metrics on now.
    pub enabled: usize,
    /// How many would be on after the change.
    pub would_be: usize,
}

/// Applies `change` to `settings`, or refuses it and leaves `settings` untouched when it would
/// take the number of enabled hosts above 500. A change that does not add hosts is always
/// allowed, so a file that is already over the limit can still be reduced.
///
/// # Errors
/// [`CapExceeded`].
pub fn apply(
    settings: &mut MetricsSettings,
    hosts: &[HostScope],
    change: &Change,
) -> Result<(), CapExceeded> {
    let before = enabled_count(settings, hosts);
    let mut next = settings.clone();
    match change {
        Change::Global(on) => next.enabled = *on,
        Change::Group { key, enabled } => {
            let g = next.groups.entry(key.clone()).or_default();
            g.enabled = *enabled;
            if *g == GroupMetrics::default() {
                next.groups.remove(key);
            }
        }
        Change::Host { alias, enabled } => {
            let h = next.hosts.entry(alias.clone()).or_default();
            h.enabled = *enabled;
            if *h == HostMetrics::default() {
                next.hosts.remove(alias);
            }
        }
    }
    let after = enabled_count(&next, hosts);
    if after > MAX_ENABLED_HOSTS && after > before {
        return Err(CapExceeded {
            limit: MAX_ENABLED_HOSTS,
            enabled: before,
            would_be: after,
        });
    }
    *settings = next;
    Ok(())
}
