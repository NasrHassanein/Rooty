//! T124: the rules behind the metrics controls — enabling at global, group and host scope,
//! the 500-host refusal and its message, pause, per-host thresholds (50–100) and no
//! thresholds at group scope (FR-018, FR-018a, FR-024, FR-025).
#![allow(clippy::unwrap_used)]

use rooty_app::i18n::I18n;
use rooty_app::metrics_controls::{
    Choice, ControlError, Scope, enabled_choice, set_enabled, set_interval, set_max_probes,
    set_paused, set_threshold, tag_renamed, usage,
};
use rooty_metrics::registry::MetricKind;
use rooty_metrics::resolve::HostScope;
use rooty_settings::settings::MetricsSettings;

fn hosts(n: usize) -> Vec<HostScope> {
    (0..n)
        .map(|i| HostScope {
            alias: format!("h{i:04}"),
            groups: vec!["tag:all".into()],
        })
        .collect()
}

fn i18n() -> I18n {
    I18n::new(Some("en-US")).unwrap()
}

#[test]
fn metrics_are_off_until_enabled_at_some_scope() {
    let s = MetricsSettings::default();
    assert_eq!(enabled_choice(&s, &Scope::Global), Choice::Off);
    assert_eq!(usage(&s, &hosts(3)), (0, 500));
}

#[test]
fn enabling_works_at_global_group_and_host_scope() {
    let all = hosts(4);
    let mut s = MetricsSettings::default();
    set_enabled(&mut s, &all, &Scope::Host("h0000".into()), Some(true)).unwrap();
    assert_eq!(usage(&s, &all).0, 1);
    set_enabled(&mut s, &all, &Scope::Group("tag:all".into()), Some(true)).unwrap();
    assert_eq!(usage(&s, &all).0, 4);
    assert_eq!(
        enabled_choice(&s, &Scope::Group("tag:all".into())),
        Choice::On
    );
    set_enabled(&mut s, &all, &Scope::Host("h0001".into()), Some(false)).unwrap();
    assert_eq!(usage(&s, &all).0, 3, "a host can opt out of its group");
    set_enabled(&mut s, &all, &Scope::Group("tag:all".into()), None).unwrap();
    assert_eq!(
        usage(&s, &all).0,
        1,
        "clearing the group override leaves the host's own"
    );
    set_enabled(&mut s, &all, &Scope::Global, Some(true)).unwrap();
    assert_eq!(usage(&s, &all).0, 3, "h0001 still opts out");
    assert_eq!(
        enabled_choice(&s, &Scope::Host("h0001".into())),
        Choice::Off
    );
    assert_eq!(
        enabled_choice(&s, &Scope::Host("h0002".into())),
        Choice::Inherit
    );
}

#[test]
fn the_501st_host_is_refused_with_the_limit_and_the_current_count_and_nothing_changes() {
    let all = hosts(501);
    let mut s = MetricsSettings::default();
    let before = s.clone();
    let err = set_enabled(&mut s, &all, &Scope::Global, Some(true)).unwrap_err();
    assert_eq!(s, before, "nothing is partially applied");
    let ControlError::TooManyHosts(c) = err else {
        panic!("{err:?}")
    };
    assert_eq!((c.limit, c.enabled, c.would_be), (500, 0, 501));
    let text = i18n().tr_text(err.message_id(), &err.args());
    assert!(text.contains("500"), "{text}");
    assert!(text.contains("0 are on now"), "{text}");
    assert!(text.contains("nothing was changed"), "{text}");
}

#[test]
fn a_group_or_host_that_would_exceed_the_limit_is_refused_too() {
    let mut all = hosts(500);
    all.push(HostScope {
        alias: "extra".into(),
        groups: vec!["tag:extra".into()],
    });
    let mut s = MetricsSettings::default();
    set_enabled(&mut s, &all, &Scope::Group("tag:all".into()), Some(true)).unwrap();
    let before = s.clone();
    let err = set_enabled(&mut s, &all, &Scope::Host("extra".into()), Some(true)).unwrap_err();
    assert!(matches!(err, ControlError::TooManyHosts(c) if c.enabled == 500));
    assert_eq!(s, before);
    let err = set_enabled(&mut s, &all, &Scope::Group("tag:extra".into()), Some(true)).unwrap_err();
    assert!(matches!(err, ControlError::TooManyHosts(_)));
    assert_eq!(s, before);
}

#[test]
fn pausing_is_one_switch() {
    let mut s = MetricsSettings::default();
    set_paused(&mut s, true);
    assert!(s.paused);
    set_paused(&mut s, false);
    assert!(!s.paused);
}

#[test]
fn intervals_have_a_ten_second_minimum_at_every_scope() {
    let mut s = MetricsSettings::default();
    for scope in [
        Scope::Global,
        Scope::Group("tag:all".into()),
        Scope::Host("a".into()),
    ] {
        assert_eq!(
            set_interval(&mut s, &scope, Some(9)),
            Err(ControlError::IntervalTooShort)
        );
        assert_eq!(
            set_interval(&mut s, &scope, Some(-5)),
            Err(ControlError::IntervalTooShort)
        );
        set_interval(&mut s, &scope, Some(10)).unwrap();
    }
    assert_eq!(s.interval_secs, 10);
    assert_eq!(s.groups["tag:all"].interval_secs, Some(10));
    assert_eq!(s.hosts["a"].interval_secs, Some(10));
    set_interval(&mut s, &Scope::Host("a".into()), None).unwrap();
    assert!(s.hosts.is_empty(), "an empty override is removed");
    set_interval(&mut s, &Scope::Global, None).unwrap();
    assert_eq!(
        s.interval_secs, 60,
        "clearing the global interval restores the default"
    );
}

#[test]
fn the_concurrent_probe_limit_is_one_to_thirty_two() {
    let mut s = MetricsSettings::default();
    assert_eq!(
        set_max_probes(&mut s, 0),
        Err(ControlError::ProbesOutOfRange)
    );
    assert_eq!(
        set_max_probes(&mut s, 33),
        Err(ControlError::ProbesOutOfRange)
    );
    set_max_probes(&mut s, 32).unwrap();
    assert_eq!(s.max_concurrent_probes, 32);
}

#[test]
fn thresholds_are_fifty_to_a_hundred_globally_and_per_host() {
    let mut s = MetricsSettings::default();
    let host = Scope::Host("web".into());
    for bad in [49, 101, 0, -1] {
        assert_eq!(
            set_threshold(&mut s, &host, MetricKind::Cpu, Some(bad)),
            Err(ControlError::ThresholdOutOfRange)
        );
        assert_eq!(
            set_threshold(&mut s, &Scope::Global, MetricKind::Cpu, Some(bad)),
            Err(ControlError::ThresholdOutOfRange)
        );
    }
    assert!(s.hosts.is_empty(), "a refused change leaves no trace");
    set_threshold(&mut s, &host, MetricKind::Cpu, Some(50)).unwrap();
    set_threshold(&mut s, &host, MetricKind::Disk, Some(100)).unwrap();
    set_threshold(&mut s, &Scope::Global, MetricKind::Memory, Some(75)).unwrap();
    assert_eq!(s.hosts["web"].thresholds.cpu, Some(50));
    assert_eq!(s.hosts["web"].thresholds.memory, None);
    assert_eq!(s.hosts["web"].thresholds.disk, Some(100));
    assert_eq!(s.thresholds.memory, 75);
    // Clearing every override removes the host entry.
    set_threshold(&mut s, &host, MetricKind::Cpu, None).unwrap();
    set_threshold(&mut s, &host, MetricKind::Disk, None).unwrap();
    assert!(s.hosts.is_empty());
}

#[test]
fn load_and_uptime_have_no_thresholds_to_set() {
    let mut s = MetricsSettings::default();
    set_threshold(&mut s, &Scope::Host("a".into()), MetricKind::Load, Some(60)).unwrap();
    assert!(
        s.hosts.is_empty(),
        "nothing to store for a metric without a threshold"
    );
}

#[test]
fn a_global_threshold_cannot_be_cleared_only_a_host_override() {
    let mut s = MetricsSettings::default();
    assert_eq!(
        set_threshold(&mut s, &Scope::Global, MetricKind::Cpu, None),
        Err(ControlError::ThresholdOutOfRange)
    );
    assert_eq!(s.thresholds.cpu, 90);
}

#[test]
fn there_are_no_thresholds_at_group_scope() {
    let mut s = MetricsSettings::default();
    let err = set_threshold(
        &mut s,
        &Scope::Group("tag:prod".into()),
        MetricKind::Cpu,
        Some(70),
    )
    .unwrap_err();
    assert_eq!(err, ControlError::NoGroupThresholds);
    assert!(s.groups.is_empty());
    assert!(
        i18n()
            .tr_text(err.message_id(), &err.args())
            .contains("not for a group")
    );
}

#[test]
fn renaming_a_tag_carries_its_metrics_overrides_and_deleting_drops_them() {
    let all = hosts(2);
    let mut s = MetricsSettings::default();
    set_enabled(&mut s, &all, &Scope::Group("tag:prod".into()), Some(true)).unwrap();
    set_interval(&mut s, &Scope::Group("tag:prod".into()), Some(30)).unwrap();
    tag_renamed(&mut s, "prod", Some("production"));
    assert!(!s.groups.contains_key("tag:prod"));
    assert_eq!(s.groups["tag:production"].enabled, Some(true));
    assert_eq!(s.groups["tag:production"].interval_secs, Some(30));
    tag_renamed(&mut s, "production", None);
    assert!(s.groups.is_empty());
    // Merging into a tag that already has overrides keeps the destination's.
    set_interval(&mut s, &Scope::Group("tag:a".into()), Some(20)).unwrap();
    set_interval(&mut s, &Scope::Group("tag:b".into()), Some(40)).unwrap();
    tag_renamed(&mut s, "a", Some("b"));
    assert_eq!(s.groups["tag:b"].interval_secs, Some(40));
    assert_eq!(s.groups.len(), 1);
    // Unrelated tags are untouched.
    tag_renamed(&mut s, "nothing", Some("else"));
    assert_eq!(s.groups.len(), 1);
}
