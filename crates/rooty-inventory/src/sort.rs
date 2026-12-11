//! Host ordering (FR-010, FR-008a). Health and metric values come from the metrics layer
//! through [`SortInputs`]; without them every host counts as "metrics off".

use std::cmp::Ordering;

use rooty_settings::settings::{ColumnId, SortKey};

use crate::host::Host;

/// Health classes, most urgent first (FR-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HealthClass {
    /// Host key changed.
    KeyChanged,
    /// Unreachable.
    Unreachable,
    /// A metric is over its threshold.
    OverThreshold,
    /// Authentication required, or host key not trusted.
    NeedsAttention,
    /// Values are stale.
    Stale,
    /// Healthy.
    Ok,
    /// Metrics could not be read.
    Unavailable,
    /// Metrics are off for the host.
    Off,
}

/// A host's health for sorting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Health {
    /// Class.
    pub class: HealthClass,
    /// Highest of CPU, memory and disk usage, 0–100.
    pub usage_pct: Option<f64>,
}

impl Health {
    /// Metrics off.
    pub const OFF: Self = Self {
        class: HealthClass::Off,
        usage_pct: None,
    };
}

/// Orders health: class first; within "over threshold" and "OK", higher usage first.
#[must_use]
pub fn cmp_health(a: &Health, b: &Health) -> Ordering {
    a.class.cmp(&b.class).then_with(|| match a.class {
        HealthClass::OverThreshold | HealthClass::Ok => b
            .usage_pct
            .unwrap_or(-1.0)
            .total_cmp(&a.usage_pct.unwrap_or(-1.0)),
        _ => Ordering::Equal,
    })
}

/// Values the inventory does not hold.
pub struct SortInputs<'a> {
    /// Health of a host.
    pub health: &'a dyn Fn(&Host) -> Health,
    /// Value of a metric column for a host (`None` = no value).
    pub metric: &'a dyn Fn(&Host, ColumnId) -> Option<f64>,
}

impl std::fmt::Debug for SortInputs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SortInputs").finish_non_exhaustive()
    }
}

impl SortInputs<'static> {
    /// No metrics: every host is "metrics off", metric columns are empty.
    #[must_use]
    pub fn none() -> Self {
        Self {
            health: &|_| Health::OFF,
            metric: &|_, _| None,
        }
    }
}

fn cmp_opt<T>(
    left: Option<T>,
    right: Option<T>,
    cmp: impl Fn(&T, &T) -> Ordering,
    descending: bool,
) -> Ordering {
    // Missing values always go last, whatever the direction.
    match (left, right) {
        (Some(l), Some(r)) => {
            let ord = cmp(&l, &r);
            if descending { ord.reverse() } else { ord }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn text(s: &str) -> String {
    s.to_lowercase()
}

/// Sorts `order` (positions in `hosts`) by `key`. Ties are broken by alias, A–Z.
pub fn sort_hosts(
    hosts: &[Host],
    order: &mut [usize],
    key: SortKey,
    descending: bool,
    inputs: &SortInputs<'_>,
) {
    let primary = |a: &Host, b: &Host| -> Ordering {
        let s = |o: Ordering| if descending { o.reverse() } else { o };
        match key {
            SortKey::Alias | SortKey::Column(ColumnId::Alias) => s(text(&a.id).cmp(&text(&b.id))),
            SortKey::Hostname | SortKey::Column(ColumnId::Hostname) => {
                s(text(&a.effective.hostname).cmp(&text(&b.effective.hostname)))
            }
            SortKey::Health | SortKey::Column(ColumnId::Status) => {
                s(cmp_health(&(inputs.health)(a), &(inputs.health)(b)))
            }
            SortKey::Column(ColumnId::User) => cmp_opt(
                a.effective.user.as_deref().map(text),
                b.effective.user.as_deref().map(text),
                Ord::cmp,
                descending,
            ),
            SortKey::Column(ColumnId::Port) => s(a.effective.port.cmp(&b.effective.port)),
            SortKey::Column(ColumnId::Tags) => {
                let t = |h: &Host| {
                    (!h.tags.is_empty()).then(|| {
                        h.tags
                            .iter()
                            .map(|t| t.key.as_str())
                            .collect::<Vec<_>>()
                            .join(",")
                    })
                };
                cmp_opt(t(a), t(b), Ord::cmp, descending)
            }
            SortKey::Column(c) => cmp_opt(
                (inputs.metric)(a, c),
                (inputs.metric)(b, c),
                f64::total_cmp,
                descending,
            ),
        }
    };
    order.sort_by(|&i, &j| {
        primary(&hosts[i], &hosts[j]).then_with(|| text(&hosts[i].id).cmp(&text(&hosts[j].id)))
    });
}
