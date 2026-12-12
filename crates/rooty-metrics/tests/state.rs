//! T119: `ProbeState` transitions, the stale rule on the effective interval, and the pause and
//! resume after a changed host key (FR-016b, FR-022).
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use rooty_metrics::Mono;
use rooty_metrics::probe::{Failure, Outcome};
use rooty_metrics::registry::MetricKind;
use rooty_metrics::state::{Category, ProbeState, Snapshot, Stamp};
use rooty_settings::settings::Thresholds;

const T: Thresholds = Thresholds {
    cpu: 90,
    memory: 90,
    disk: 90,
};

fn at(secs: u64) -> Stamp {
    Stamp {
        mono: Mono::from_secs(secs),
        // Wall time is only for display: make it deliberately unrelated to running time.
        wall: SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 - secs),
    }
}

fn secs(s: u64) -> Mono {
    Mono::from_secs(s)
}

fn good(cpu: f64) -> Outcome {
    Outcome::Success(BTreeMap::from([
        (MetricKind::Cpu, cpu),
        (MetricKind::Memory, 40.0),
        (MetricKind::Disk, 50.0),
        (MetricKind::Load, 0.5),
        (MetricKind::Uptime, 100.0),
    ]))
}

fn bad(state: ProbeState, reason: &str) -> Outcome {
    Outcome::Failure(Failure {
        state,
        reason: reason.into(),
        hop: None,
    })
}

fn enabled() -> Snapshot {
    let mut s = Snapshot::disabled();
    s.enable();
    s
}

#[test]
fn a_new_host_is_disabled_then_pending_then_ok() {
    let mut s = Snapshot::disabled();
    assert_eq!(s.state, ProbeState::Disabled);
    s.enable();
    assert_eq!(s.state, ProbeState::Pending);
    s.record(&good(10.0), at(1), &T);
    assert_eq!(s.state, ProbeState::Ok);
    assert_eq!(s.collected_at, Some(at(1)));
    assert_eq!(s.attempted_at, Some(at(1)));
    assert_eq!(s.last_error, None);
}

#[test]
fn a_disabled_host_ignores_late_results() {
    let mut s = Snapshot::disabled();
    s.record(&good(10.0), at(1), &T);
    assert_eq!(s.state, ProbeState::Disabled);
    assert_eq!(s.values.len(), 0);
}

#[test]
fn the_first_probe_can_fail_in_every_way() {
    for state in [
        ProbeState::Unreachable,
        ProbeState::AuthRequired,
        ProbeState::HostKeyUntrusted,
        ProbeState::HostKeyChanged,
        ProbeState::Unavailable,
    ] {
        let mut s = enabled();
        s.record(&bad(state, "why"), at(5), &T);
        assert_eq!(s.state, state);
        assert_eq!(s.last_error.as_deref(), Some("why"));
        assert_eq!(s.collected_at, None, "nothing was ever collected");
        assert_eq!(s.attempted_at, Some(at(5)));
    }
}

#[test]
fn an_unreachable_host_keeps_its_last_values_marked_stale() {
    let mut s = enabled();
    s.record(&good(33.0), at(10), &T);
    s.record(&bad(ProbeState::Unreachable, "timed out"), at(70), &T);
    assert_eq!(s.state, ProbeState::Unreachable);
    assert_eq!(s.values[&MetricKind::Cpu], 33.0);
    assert!(s.values_are_stale());
    assert_eq!(s.collected_at, Some(at(10)));
    assert_eq!(s.attempted_at, Some(at(70)));
    s.record(&good(20.0), at(130), &T);
    assert_eq!(s.state, ProbeState::Ok, "the next good probe recovers");
    assert_eq!(s.last_error, None);
    assert!(!s.values_are_stale());
}

#[test]
fn ok_becomes_stale_after_more_than_twice_the_interval_and_not_before() {
    let mut s = enabled();
    s.record(&good(10.0), at(100), &T);
    let interval = Duration::from_secs(60);
    s.tick(secs(100 + 120), interval);
    assert_eq!(s.state, ProbeState::Ok, "exactly twice is still fresh");
    s.tick(secs(100 + 121), interval);
    assert_eq!(s.state, ProbeState::Stale);
    assert_eq!(s.age(secs(300)), Some(Duration::from_secs(200)));
}

#[test]
fn staleness_follows_the_effective_interval_not_the_configured_one() {
    // 60 s configured, doubled on battery: 120 s effective, so 200 s old is not yet stale.
    let mut s = enabled();
    s.record(&good(10.0), at(0), &T);
    s.tick(secs(200), Duration::from_secs(120));
    assert_eq!(s.state, ProbeState::Ok);
    s.tick(secs(200), Duration::from_secs(60));
    assert_eq!(s.state, ProbeState::Stale);
}

#[test]
fn the_wall_clock_plays_no_part() {
    let mut s = enabled();
    // Collected "in the far future" by the wall clock, but only 10 s ago in running time.
    let stamp = Stamp {
        mono: secs(1000),
        wall: SystemTime::UNIX_EPOCH + Duration::from_secs(9_999_999_999),
    };
    s.record(&good(10.0), stamp, &T);
    s.tick(secs(1010), Duration::from_secs(60));
    assert_eq!(s.state, ProbeState::Ok);
}

#[test]
fn a_failure_state_is_not_turned_into_stale() {
    let mut s = enabled();
    s.record(&good(10.0), at(0), &T);
    s.record(&bad(ProbeState::AuthRequired, "denied"), at(60), &T);
    s.tick(secs(10_000), Duration::from_secs(60));
    assert_eq!(s.state, ProbeState::AuthRequired);
}

#[test]
fn a_stale_host_recovers_with_the_next_good_probe() {
    let mut s = enabled();
    s.record(&good(10.0), at(0), &T);
    s.tick(secs(500), Duration::from_secs(60));
    assert_eq!(s.state, ProbeState::Stale);
    s.record(&good(11.0), at(500), &T);
    assert_eq!(s.state, ProbeState::Ok);
}

#[test]
fn a_changed_host_key_pauses_probes_until_checked_again() {
    let mut s = enabled();
    s.record(&good(10.0), at(0), &T);
    assert!(!s.probes_paused());
    s.record(&bad(ProbeState::HostKeyChanged, "changed"), at(60), &T);
    assert!(s.probes_paused());
    assert_eq!(s.state, ProbeState::HostKeyChanged);
    s.tick(secs(10_000), Duration::from_secs(60));
    assert_eq!(
        s.state,
        ProbeState::HostKeyChanged,
        "stays until the user acts"
    );
    s.check_again();
    assert!(!s.probes_paused());
    assert_eq!(s.state, ProbeState::Pending);
    assert_eq!(s.values[&MetricKind::Cpu], 10.0, "old values are kept");
    // check_again does nothing in any other state.
    let mut ok = enabled();
    ok.record(&good(1.0), at(0), &T);
    ok.check_again();
    assert_eq!(ok.state, ProbeState::Ok);
}

#[test]
fn disabling_forgets_everything() {
    let mut s = enabled();
    s.record(&good(95.0), at(0), &T);
    s.disable();
    assert_eq!(s, Snapshot::disabled());
}

#[test]
fn over_threshold_names_the_metrics_and_only_counts_while_ok() {
    let mut s = enabled();
    s.record(&good(95.0), at(0), &T);
    assert_eq!(
        s.over_threshold().iter().copied().collect::<Vec<_>>(),
        [MetricKind::Cpu]
    );
    assert_eq!(s.category(), Category::OverThreshold);
    s.tick(secs(1000), Duration::from_secs(60));
    assert_eq!(
        s.over_threshold().len(),
        0,
        "stale values are not highlighted"
    );
    assert_eq!(s.category(), Category::Stale);
}

#[test]
fn changing_a_threshold_updates_the_highlight() {
    let mut s = enabled();
    s.record(&good(70.0), at(0), &T);
    assert_eq!(s.over_threshold().len(), 0);
    s.set_thresholds(&Thresholds { cpu: 60, ..T });
    assert_eq!(s.over_threshold().len(), 1);
    s.set_thresholds(&T);
    assert_eq!(s.over_threshold().len(), 0);
}

#[test]
fn health_order_follows_fr010() {
    let mut ranks = Vec::new();
    let mut add = |s: &Snapshot| ranks.push((s.health_rank(), s.category()));
    let with = |outcome: Outcome| {
        let mut s = enabled();
        s.record(&outcome, at(0), &T);
        s
    };
    add(&with(bad(ProbeState::HostKeyChanged, "")));
    add(&with(bad(ProbeState::Unreachable, "")));
    add(&with(good(99.0)));
    add(&with(bad(ProbeState::AuthRequired, "")));
    add(&with(bad(ProbeState::HostKeyUntrusted, "")));
    let mut stale = with(good(1.0));
    stale.tick(secs(10_000), Duration::from_secs(10));
    add(&stale);
    add(&with(good(1.0)));
    add(&with(bad(ProbeState::Unavailable, "")));
    add(&enabled());
    add(&Snapshot::disabled());
    let order: Vec<u8> = ranks.iter().map(|r| r.0).collect();
    assert_eq!(order, [1, 2, 3, 4, 4, 5, 6, 7, 8, 8]);
}
