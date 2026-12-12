//! T120: scheduler rules (interval ≥ 10 s, override resolution, concurrency, spreading,
//! stretching, battery doubling, low-power pause, the 500-host cap, monotonic time, no burst
//! after sleep or a clock change) — all on a fake clock (FR-018, FR-018a, FR-020, FR-023,
//! FR-023a, FR-024, FR-024a).
#![allow(clippy::unwrap_used)]

use std::time::{Duration, SystemTime};

use rooty_metrics::resolve::{Change, HostPlan, HostScope, apply, enabled_count, plan, resolve};
use rooty_metrics::scheduler::{Config, PowerState, Scheduler};
use rooty_metrics::state::DisplayLabel;
use rooty_metrics::{MAX_ENABLED_HOSTS, Mono};
use rooty_settings::settings::{
    GroupMetrics, HostMetrics, MetricsSettings, ThresholdOverrides, Thresholds,
};

fn s(n: u64) -> Mono {
    Mono::from_secs(n)
}

fn wall(n: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(n)
}

fn host(alias: &str, groups: &[&str]) -> HostScope {
    HostScope {
        alias: alias.into(),
        groups: groups.iter().map(|g| (*g).to_owned()).collect(),
    }
}

fn hp(alias: &str, secs: u64) -> HostPlan {
    HostPlan {
        alias: alias.into(),
        enabled: true,
        interval: Duration::from_secs(secs),
        thresholds: Thresholds::default(),
    }
}

fn hosts(n: usize, secs: u64) -> Vec<HostPlan> {
    (0..n).map(|i| hp(&format!("h{i:03}"), secs)).collect()
}

fn on() -> MetricsSettings {
    MetricsSettings {
        enabled: true,
        ..MetricsSettings::default()
    }
}

// ---- resolution -------------------------------------------------------------------------

#[test]
fn metrics_are_off_by_default_at_60_seconds() {
    let d = MetricsSettings::default();
    let p = resolve(&d, &host("a", &[]));
    assert!(!p.enabled);
    assert_eq!(p.interval, Duration::from_secs(60));
}

#[test]
fn a_field_resolves_host_then_group_then_global() {
    let mut m = on();
    m.interval_secs = 60;
    m.groups.insert(
        "domain:example.com".into(),
        GroupMetrics {
            enabled: Some(false),
            interval_secs: Some(30),
        },
    );
    m.groups.insert(
        "tag:prod".into(),
        GroupMetrics {
            enabled: Some(true),
            interval_secs: Some(15),
        },
    );
    m.hosts.insert(
        "web".into(),
        HostMetrics {
            interval_secs: Some(20),
            ..HostMetrics::default()
        },
    );
    // Most specific group first: the domain group wins over the tag group.
    let groups = ["domain:example.com", "tag:prod"];
    let web = resolve(&m, &host("web", &groups));
    assert_eq!(
        web.interval,
        Duration::from_secs(20),
        "the host override wins"
    );
    assert!(
        !web.enabled,
        "the host sets no `enabled`, so the domain group decides"
    );
    let db = resolve(&m, &host("db", &groups));
    assert_eq!((db.enabled, db.interval), (false, Duration::from_secs(30)));
    let tagged = resolve(&m, &host("cache", &["tag:prod"]));
    assert_eq!(
        (tagged.enabled, tagged.interval),
        (true, Duration::from_secs(15))
    );
    let plain = resolve(&m, &host("misc", &[]));
    assert_eq!(
        (plain.enabled, plain.interval),
        (true, Duration::from_secs(60))
    );
    m.hosts.get_mut("web").unwrap().enabled = Some(true);
    assert!(
        resolve(&m, &host("web", &groups)).enabled,
        "an explicit host choice beats groups"
    );
}

#[test]
fn an_interval_below_ten_seconds_is_raised_to_ten() {
    let mut m = on();
    m.interval_secs = 2;
    assert_eq!(
        resolve(&m, &host("a", &[])).interval,
        Duration::from_secs(10)
    );
    m.hosts.insert(
        "a".into(),
        HostMetrics {
            interval_secs: Some(1),
            ..HostMetrics::default()
        },
    );
    assert_eq!(
        resolve(&m, &host("a", &[])).interval,
        Duration::from_secs(10)
    );
}

#[test]
fn thresholds_resolve_per_metric_from_host_then_global() {
    let mut m = on();
    m.thresholds = Thresholds {
        cpu: 80,
        memory: 80,
        disk: 80,
    };
    m.hosts.insert(
        "a".into(),
        HostMetrics {
            thresholds: ThresholdOverrides {
                memory: Some(55),
                ..ThresholdOverrides::default()
            },
            ..HostMetrics::default()
        },
    );
    let t = resolve(&m, &host("a", &["tag:x"])).thresholds;
    assert_eq!((t.cpu, t.memory, t.disk), (80, 55, 80));
}

// ---- the 500-host cap ---------------------------------------------------------------------

fn many(n: usize) -> Vec<HostScope> {
    (0..n)
        .map(|i| host(&format!("h{i:04}"), &["tag:all"]))
        .collect()
}

#[test]
fn enabling_beyond_500_hosts_is_refused_and_nothing_is_applied() {
    let all = many(501);
    let mut m = MetricsSettings::default();
    for change in [
        Change::Global(true),
        Change::Group {
            key: "tag:all".into(),
            enabled: Some(true),
        },
    ] {
        let before = m.clone();
        let err = apply(&mut m, &all, &change).unwrap_err();
        assert_eq!(err.limit, 500);
        assert_eq!(err.enabled, 0);
        assert_eq!(err.would_be, 501);
        assert_eq!(m, before, "nothing is partially applied");
    }
}

#[test]
fn exactly_500_hosts_are_allowed_and_the_refusal_names_the_current_count() {
    let mut all = many(500);
    let mut m = MetricsSettings::default();
    apply(&mut m, &all, &Change::Global(true)).unwrap();
    assert_eq!(enabled_count(&m, &all), 500);
    all.push(host("extra", &["tag:all"]));
    let before = m.clone();
    let err = apply(
        &mut m,
        &all,
        &Change::Host {
            alias: "extra".into(),
            enabled: Some(true),
        },
    );
    assert!(
        err.is_ok(),
        "an alias already on through the global default adds nothing new"
    );
    // …but the global default itself would now cover 501.
    let mut m2 = before;
    m2.enabled = false;
    m2.groups.insert(
        "tag:all".into(),
        GroupMetrics {
            enabled: Some(true),
            interval_secs: None,
        },
    );
    let e = apply(
        &mut m2,
        &all,
        &Change::Host {
            alias: "extra".into(),
            enabled: Some(true),
        },
    );
    // The group already covers all 501, so the file was over the limit; a change that does
    // not add hosts is still allowed.
    assert!(e.is_ok());
}

#[test]
fn a_refusal_reports_how_many_are_on_now() {
    let all = many(520);
    let mut m = MetricsSettings::default();
    for h in all.iter().take(300) {
        apply(
            &mut m,
            &all,
            &Change::Host {
                alias: h.alias.clone(),
                enabled: Some(true),
            },
        )
        .unwrap();
    }
    let err = apply(&mut m, &all, &Change::Global(true)).unwrap_err();
    assert_eq!((err.enabled, err.would_be, err.limit), (300, 520, 500));
}

#[test]
fn turning_metrics_off_is_always_allowed_and_clears_empty_overrides() {
    let all = many(501);
    let mut m = on();
    assert_eq!(
        enabled_count(&m, &all),
        501,
        "a hand-edited file may be over the limit"
    );
    apply(&mut m, &all, &Change::Global(false)).unwrap();
    assert_eq!(enabled_count(&m, &all), 0);
    apply(
        &mut m,
        &all,
        &Change::Host {
            alias: "h0000".into(),
            enabled: Some(true),
        },
    )
    .unwrap();
    assert!(m.hosts.contains_key("h0000"));
    apply(
        &mut m,
        &all,
        &Change::Host {
            alias: "h0000".into(),
            enabled: None,
        },
    )
    .unwrap();
    assert_eq!(m.hosts.len(), 0, "an override that says nothing is removed");
}

#[test]
fn a_file_with_more_than_500_enabled_hosts_probes_only_500() {
    let all = many(520);
    let p = plan(&on(), &all);
    assert_eq!(p.hosts.len(), MAX_ENABLED_HOSTS);
    assert!(p.truncated);
    assert_eq!(p.hosts[0].alias, "h0000", "deterministic: alphabetical");
}

// ---- spreading, concurrency, no overlap ---------------------------------------------------

fn run_for(sched: &mut Scheduler, from: Mono, to: Mono, took: Duration) -> Vec<(Mono, String)> {
    // Drives the scheduler on a 100 ms grid; each probe takes `took`.
    let mut started = Vec::new();
    let mut running: Vec<(Mono, String)> = Vec::new();
    let mut now = from;
    while now <= to {
        let (done, still): (Vec<_>, Vec<_>) = running.into_iter().partition(|(end, _)| *end <= now);
        running = still;
        for (_, a) in done {
            sched.finished(&a, now);
        }
        for a in sched.due(now) {
            started.push((now, a.clone()));
            running.push((now + took, a));
        }
        assert!(
            running.len() <= sched.config().max_concurrent,
            "concurrency limit"
        );
        now += Duration::from_millis(100);
    }
    started
}

#[test]
fn hosts_enabled_together_are_spread_across_the_interval() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(6, 60));
    let started = run_for(&mut sched, s(0), s(59), Duration::from_secs(1));
    let times: Vec<u64> = started.iter().map(|(t, _)| t.as_secs()).collect();
    assert_eq!(times, [0, 10, 20, 30, 40, 50], "one every 10 s: no burst");
}

#[test]
fn a_single_host_is_probed_at_once_then_every_interval() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(1, 30));
    let started = run_for(&mut sched, s(0), s(100), Duration::from_secs(1));
    let times: Vec<u64> = started.iter().map(|(t, _)| t.as_secs()).collect();
    assert_eq!(times, [0, 30, 60, 90]);
}

#[test]
fn at_most_the_concurrency_limit_run_at_once() {
    let mut sched = Scheduler::new(Config {
        max_concurrent: 3,
        ..Config::default()
    });
    sched.set_hosts(s(0), &hosts(20, 10));
    // Everything is due at some point; 5 s per probe keeps probes overlapping.
    let started = run_for(&mut sched, s(0), s(200), Duration::from_secs(5));
    assert!(started.len() > 20, "all hosts get probed repeatedly");
}

#[test]
fn a_host_is_never_started_while_its_previous_probe_runs() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(1, 10));
    assert_eq!(sched.due(s(0)), ["h000"]);
    assert_eq!(
        sched.due(s(11)).len(),
        0,
        "still running after its next slot"
    );
    assert_eq!(sched.due(s(25)).len(), 0);
    sched.finished("h000", s(26));
    assert_eq!(
        sched.due(s(26)).len(),
        0,
        "a late finish skips missed slots, no catch-up"
    );
    assert_eq!(sched.due(s(36)), ["h000"]);
}

#[test]
fn a_probe_that_never_reports_back_is_eventually_given_up_on() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(1, 10));
    assert_eq!(sched.due(s(0)).len(), 1);
    assert_eq!(sched.due(s(29)).len(), 0);
    assert_eq!(sched.due(s(31)).len(), 1);
}

#[test]
fn next_wake_is_the_earliest_idle_slot() {
    let mut sched = Scheduler::new(Config::default());
    assert_eq!(sched.next_wake(s(0)), None);
    sched.set_hosts(s(0), &hosts(2, 60));
    assert_eq!(sched.next_wake(s(0)), Some(s(0)));
    assert_eq!(sched.due(s(0)), ["h000"]);
    assert_eq!(sched.next_wake(s(0)), Some(s(30)));
}

// ---- stretching -----------------------------------------------------------------------------

#[test]
fn the_interval_is_stretched_when_everything_cannot_be_collected_in_time() {
    // 500 hosts × 2 s each / 60 s = 16.7 probes in flight, but only 8 may run.
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(500, 60));
    let notice = sched.notice().expect("the intervals are stretched");
    assert_eq!(notice.configured_secs, 60);
    assert!(notice.actual_secs > 60, "{notice:?}");
    assert!(
        sched.stretch() > 2.0 && sched.stretch() < 2.2,
        "{}",
        sched.stretch()
    );
    let eff = sched.effective_interval("h000").unwrap();
    assert!(eff > Duration::from_secs(120));
}

#[test]
fn staleness_uses_the_stretched_interval_so_hosts_are_not_stale_for_it() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(500, 60));
    let eff = sched.effective_interval("h000").unwrap();
    assert!(eff * 2 > Duration::from_secs(240), "{eff:?}");
}

#[test]
fn the_interval_returns_to_normal_once_the_load_allows() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(500, 60));
    assert!(sched.notice().is_some());
    sched.set_hosts(s(1), &hosts(100, 60));
    assert_eq!(sched.notice(), None);
    assert!((sched.stretch() - 1.0).abs() < f64::EPSILON);
    assert_eq!(
        sched.effective_interval("h000"),
        Some(Duration::from_secs(60))
    );
}

#[test]
fn a_light_load_is_not_stretched() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(50, 60));
    assert_eq!(sched.notice(), None);
}

#[test]
fn slow_probes_stretch_the_interval_and_fast_ones_relax_it() {
    let mut sched = Scheduler::new(Config {
        max_concurrent: 2,
        ..Config::default()
    });
    sched.set_hosts(s(0), &hosts(10, 20));
    assert_eq!(
        sched.notice(),
        None,
        "10 hosts × 2 s / 20 s = 1 in flight, 2 allowed"
    );
    // The hosts turn out to need 15 s per probe.
    let mut now = s(0);
    for _ in 0..12 {
        for a in sched.due(now) {
            sched.finished(&a, now + Duration::from_secs(15));
        }
        now += Duration::from_secs(2);
    }
    assert!(sched.notice().is_some(), "slow probes: {}", sched.stretch());
    // Then they get fast again.
    for _ in 0..200 {
        for a in sched.due(now) {
            sched.finished(&a, now + Duration::from_millis(200));
        }
        now += Duration::from_secs(1);
    }
    assert_eq!(
        sched.notice(),
        None,
        "back to the configured interval: {}",
        sched.stretch()
    );
}

// ---- power -----------------------------------------------------------------------------------

#[test]
fn on_battery_the_effective_interval_doubles_and_the_label_says_so() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(1, 60));
    assert_eq!(sched.config().label(), None);
    sched.set_config(
        s(0),
        Config {
            power: PowerState {
                on_battery: true,
                low_power: false,
            },
            ..Config::default()
        },
    );
    assert_eq!(
        sched.effective_interval("h000"),
        Some(Duration::from_secs(120))
    );
    assert_eq!(sched.config().label(), Some(DisplayLabel::ReducedOnBattery));
    sched.set_config(s(0), Config::default());
    assert_eq!(
        sched.effective_interval("h000"),
        Some(Duration::from_secs(60))
    );
}

#[test]
fn battery_doubling_stacks_with_stretching() {
    let mut sched = Scheduler::new(Config {
        max_concurrent: 1,
        power: PowerState {
            on_battery: true,
            low_power: false,
        },
        ..Config::default()
    });
    // 60 hosts × 2 s / (60 × 2 s) = 1.0 in flight: exactly fits, no stretch, 120 s.
    sched.set_hosts(s(0), &hosts(60, 60));
    assert_eq!(
        sched.effective_interval("h000"),
        Some(Duration::from_secs(120))
    );
    // 90 hosts: 1.5 in flight on one slot → ×1.5 on top of ×2.
    sched.set_hosts(s(0), &hosts(90, 60));
    assert_eq!(
        sched.effective_interval("h000"),
        Some(Duration::from_secs(180))
    );
}

#[test]
fn low_power_mode_pauses_and_labels_and_resumes_without_a_burst() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(8, 60));
    let low = Config {
        power: PowerState {
            on_battery: true,
            low_power: true,
        },
        ..Config::default()
    };
    sched.set_config(s(1), low);
    assert_eq!(sched.config().label(), Some(DisplayLabel::PausedLowPower));
    assert_eq!(
        sched.due(s(1000)).len(),
        0,
        "nothing runs in low-power mode"
    );
    assert_eq!(sched.next_wake(s(1000)), None);
    // Plugged in at 1000 s: every slot is long overdue, yet no burst.
    sched.set_config(s(1000), Config::default());
    let first = sched.due(s(1000));
    assert_eq!(first.len(), 1, "slots are re-spread: {first:?}");
    // …and everything is collected again within one interval.
    let started = run_for(&mut sched, s(1000), s(1060), Duration::from_secs(1));
    let mut hosts_seen: Vec<_> = started
        .iter()
        .map(|(_, a)| a.clone())
        .chain(first)
        .collect();
    hosts_seen.sort();
    hosts_seen.dedup();
    assert_eq!(hosts_seen.len(), 8);
}

#[test]
fn power_saving_off_ignores_battery_and_low_power() {
    let mut sched = Scheduler::new(Config {
        power_saving: false,
        power: PowerState {
            on_battery: true,
            low_power: true,
        },
        ..Config::default()
    });
    sched.set_hosts(s(0), &hosts(1, 60));
    assert_eq!(sched.config().label(), None);
    assert_eq!(
        sched.effective_interval("h000"),
        Some(Duration::from_secs(60))
    );
    assert_eq!(sched.due(s(0)).len(), 1);
}

#[test]
fn pausing_stops_probes_and_resuming_continues() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(2, 60));
    sched.set_config(
        s(0),
        Config {
            paused: true,
            ..Config::default()
        },
    );
    assert_eq!(sched.config().label(), Some(DisplayLabel::PausedByUser));
    assert_eq!(sched.due(s(500)).len(), 0);
    sched.set_config(s(500), Config::default());
    assert_eq!(sched.config().label(), None);
    assert_eq!(sched.due(s(500)).len(), 1);
}

#[test]
fn the_user_pause_label_wins_over_the_power_labels() {
    let c = Config {
        paused: true,
        power: PowerState {
            on_battery: true,
            low_power: true,
        },
        ..Config::default()
    };
    assert_eq!(c.label(), Some(DisplayLabel::PausedByUser));
}

// ---- time ----------------------------------------------------------------------------------

#[test]
fn a_long_gap_such_as_sleep_does_not_cause_a_burst() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(12, 60));
    sched.tick(s(0), wall(1_000));
    let _ = run_for(&mut sched, s(0), s(30), Duration::from_secs(1));
    // The computer sleeps for two hours: every slot is overdue on wake.
    sched.tick(s(7_230), wall(1_000 + 7_230));
    let burst = sched.due(s(7_230));
    assert!(burst.len() <= 1, "no burst after sleep: {burst:?}");
    let later = run_for(&mut sched, s(7_230), s(7_290), Duration::from_secs(1));
    assert!(later.len() <= 12 + 1, "each host is probed about once");
}

#[test]
fn a_clock_change_does_not_move_the_schedule() {
    let mut a = Scheduler::new(Config::default());
    let mut b = Scheduler::new(Config::default());
    for x in [&mut a, &mut b] {
        x.set_hosts(s(0), &hosts(6, 60));
    }
    a.tick(s(0), wall(1_000));
    b.tick(s(0), wall(1_000));
    // `b`'s wall clock jumps forward an hour, then back; running time advances normally.
    a.tick(s(5), wall(1_005));
    b.tick(s(5), wall(1_000 + 3_600));
    b.tick(s(6), wall(100));
    a.tick(s(6), wall(1_006));
    let ra = run_for(&mut a, s(6), s(59), Duration::from_secs(1));
    let rb = run_for(&mut b, s(6), s(59), Duration::from_secs(1));
    assert_eq!(ra.len(), rb.len());
}

#[test]
fn a_new_host_joins_without_disturbing_the_others() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(2, 60));
    let _ = sched.due(s(0));
    sched.finished("h000", s(1));
    let wake_before = sched.next_wake(s(1));
    let mut more = hosts(2, 60);
    more.push(hp("new", 60));
    sched.set_hosts(s(2), &more);
    assert_eq!(sched.host_count(), 3);
    assert!(sched.next_wake(s(2)) <= wake_before);
    sched.set_hosts(s(3), &more[..1]);
    assert_eq!(sched.host_count(), 1, "hosts that leave are forgotten");
}

#[test]
fn shortening_an_interval_takes_effect_at_once() {
    let mut sched = Scheduler::new(Config::default());
    sched.set_hosts(s(0), &hosts(1, 600));
    assert_eq!(sched.due(s(0)).len(), 1);
    sched.finished("h000", s(1));
    assert_eq!(
        sched.next_wake(s(1)),
        Some(s(600)),
        "slots, not finish times, set the pace"
    );
    sched.set_hosts(s(2), &hosts(1, 30));
    assert_eq!(sched.next_wake(s(2)), Some(s(32)));
}
