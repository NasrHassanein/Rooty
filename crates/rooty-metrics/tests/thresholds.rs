//! T121: thresholds per metric (50–100), per-host overrides, no group scope, and the
//! triggering metrics named (FR-025).
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use rooty_metrics::registry::MetricKind;
use rooty_metrics::thresholds::{OutOfRange, effective, of, over, validate};
use rooty_settings::settings::{
    GroupMetrics, MetricsSettings, ThresholdOverrides, Thresholds, limits,
};

fn values(cpu: f64, mem: f64, disk: f64) -> BTreeMap<MetricKind, f64> {
    BTreeMap::from([
        (MetricKind::Cpu, cpu),
        (MetricKind::Memory, mem),
        (MetricKind::Disk, disk),
        (MetricKind::Load, 500.0),
        (MetricKind::Uptime, 1e9),
    ])
}

#[test]
fn thresholds_are_accepted_from_50_to_100() {
    assert_eq!(validate(50), Ok(50));
    assert_eq!(validate(100), Ok(100));
    assert_eq!(validate(49), Err(OutOfRange(49)));
    assert_eq!(validate(101), Err(OutOfRange(101)));
    assert_eq!(validate(-1), Err(OutOfRange(-1)));
    assert_eq!(limits::THRESHOLD, 50..=100);
}

#[test]
fn the_defaults_are_90_percent_each() {
    assert_eq!(
        MetricsSettings::default().thresholds,
        Thresholds {
            cpu: 90,
            memory: 90,
            disk: 90
        }
    );
}

#[test]
fn a_value_must_be_strictly_above_to_trigger() {
    let t = Thresholds::default();
    assert_eq!(over(&values(90.0, 90.0, 90.0), &t).len(), 0);
    assert_eq!(
        over(&values(90.1, 10.0, 10.0), &t)
            .into_iter()
            .collect::<Vec<_>>(),
        [MetricKind::Cpu]
    );
    let hundred = Thresholds {
        cpu: 100,
        memory: 100,
        disk: 100,
    };
    assert_eq!(
        over(&values(100.0, 100.0, 100.0), &hundred).len(),
        0,
        "100 never triggers"
    );
}

#[test]
fn the_highlight_names_every_triggering_metric_and_only_those() {
    let t = Thresholds::default();
    let kinds: Vec<_> = over(&values(95.0, 50.0, 99.0), &t).into_iter().collect();
    assert_eq!(kinds, [MetricKind::Cpu, MetricKind::Disk]);
}

#[test]
fn load_and_uptime_never_have_a_threshold() {
    let t = Thresholds::default();
    assert_eq!(of(&t, MetricKind::Load), None);
    assert_eq!(of(&t, MetricKind::Uptime), None);
    // Huge load and uptime values do not highlight anything.
    assert_eq!(over(&values(0.0, 0.0, 0.0), &t).len(), 0);
}

#[test]
fn each_metric_resolves_host_then_global() {
    let global = Thresholds {
        cpu: 90,
        memory: 80,
        disk: 70,
    };
    let host = ThresholdOverrides {
        cpu: Some(60),
        memory: None,
        disk: Some(95),
    };
    assert_eq!(
        effective(&global, &host),
        Thresholds {
            cpu: 60,
            memory: 80,
            disk: 95
        }
    );
    assert_eq!(effective(&global, &ThresholdOverrides::default()), global);
}

#[test]
fn a_per_host_override_changes_what_is_highlighted() {
    let global = Thresholds::default();
    let strict = effective(
        &global,
        &ThresholdOverrides {
            cpu: Some(50),
            ..ThresholdOverrides::default()
        },
    );
    let v = values(60.0, 10.0, 10.0);
    assert_eq!(over(&v, &global).len(), 0);
    assert_eq!(over(&v, &strict).len(), 1);
}

#[test]
fn group_overrides_have_no_thresholds() {
    // The type itself cannot hold one (FR-025: global and host scopes only).
    let g = GroupMetrics::default();
    assert_eq!(
        g,
        GroupMetrics {
            enabled: None,
            interval_secs: None
        }
    );
}
