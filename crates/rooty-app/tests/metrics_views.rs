//! T123: metric display on cards, rows and details, state labels, "updated X ago" and the
//! status summary text (FR-010b, FR-019a, FR-022, FR-024a).
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::time::{Duration, SystemTime};

use rooty_app::i18n::I18n;
use rooty_app::metrics_display::{
    NONE, ago_text, card_metrics, cell_text, details_rows, summary_text, uptime_text,
};
use rooty_app::metrics_hub::{Frame, MetricsHub};
use rooty_inventory::sort::HealthClass;
use rooty_metrics::Mono;
use rooty_metrics::probe::{Failure, Outcome};
use rooty_metrics::registry::MetricKind;
use rooty_metrics::resolve::HostScope;
use rooty_metrics::scheduler::PowerState;
use rooty_metrics::state::{DisplayLabel, ProbeState, Snapshot, Stamp};
use rooty_settings::settings::{ColumnId, MetricsSettings, Thresholds};

fn i18n() -> I18n {
    I18n::new(Some("en-US")).unwrap()
}

fn s(n: u64) -> Mono {
    Mono::from_secs(n)
}

fn stamp(secs: u64) -> Stamp {
    Stamp {
        mono: s(secs),
        wall: SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000 + secs),
    }
}

fn good(cpu: f64, mem: f64, disk: f64) -> Outcome {
    Outcome::Success(BTreeMap::from([
        (MetricKind::Cpu, cpu),
        (MetricKind::Memory, mem),
        (MetricKind::Disk, disk),
        (MetricKind::Load, 0.42),
        (MetricKind::Uptime, 864_000.0),
    ]))
}

fn failed(state: ProbeState, reason: &str) -> Outcome {
    Outcome::Failure(Failure {
        state,
        reason: reason.into(),
        hop: None,
    })
}

fn snap(outcome: &Outcome, at: u64) -> Snapshot {
    let mut x = Snapshot::disabled();
    x.enable();
    x.record(outcome, stamp(at), &Thresholds::default());
    x
}

#[test]
fn a_card_shows_three_bars_load_uptime_status_and_the_age() {
    let c = card_metrics(&snap(&good(12.5, 63.0, 41.0), 100), s(140), &i18n()).unwrap();
    let bars: Vec<_> = c
        .bars
        .iter()
        .map(|b| (b.name.as_str(), b.text.as_str()))
        .collect();
    assert_eq!(bars, [("CPU", "13%"), ("Memory", "63%"), ("Disk", "41%")]);
    assert!((c.bars[1].fraction - 0.63).abs() < 1e-6);
    assert_eq!(c.load, "Load 0.42");
    assert_eq!(c.uptime, "Up 10 d 0 h");
    assert_eq!(c.status, "OK");
    assert_eq!(c.updated.as_deref(), Some("Updated 40 s ago"));
    assert_eq!(c.label, None);
    assert_eq!(c.highlight, None);
    assert!(!c.dimmed);
    assert!(c.bars.iter().all(|b| !b.over));
}

#[test]
fn a_card_has_no_metric_area_when_metrics_are_off() {
    assert_eq!(card_metrics(&Snapshot::disabled(), s(0), &i18n()), None);
}

#[test]
fn before_the_first_probe_values_are_dashes_and_the_state_is_waiting() {
    let mut p = Snapshot::disabled();
    p.enable();
    let c = card_metrics(&p, s(5), &i18n()).unwrap();
    assert_eq!(c.status, "Waiting for first update");
    assert!(c.bars.iter().all(|b| b.text == NONE && b.fraction == 0.0));
    assert_eq!(c.updated, None);
}

#[test]
fn over_threshold_names_the_metrics_in_text_and_speech() {
    let c = card_metrics(&snap(&good(95.0, 20.0, 99.0), 0), s(1), &i18n()).unwrap();
    assert_eq!(c.highlight.as_deref(), Some("Over threshold: CPU, Disk"));
    let over: Vec<_> = c
        .bars
        .iter()
        .filter(|b| b.over)
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(over, ["CPU", "Disk"]);
    assert!(
        c.spoken.contains("Over threshold: CPU, Disk"),
        "{}",
        c.spoken
    );
    assert!(c.spoken.starts_with("OK, CPU 95%"), "{}", c.spoken);
}

#[test]
fn an_unreachable_host_keeps_its_numbers_dimmed_with_the_state_in_words() {
    let mut x = snap(&good(10.0, 20.0, 30.0), 0);
    x.record(
        &failed(ProbeState::Unreachable, "timed out"),
        stamp(60),
        &Thresholds::default(),
    );
    let c = card_metrics(&x, s(70), &i18n()).unwrap();
    assert_eq!(c.status, "Unreachable");
    assert!(c.dimmed);
    assert_eq!(c.bars[0].text, "10%");
    assert_eq!(
        c.updated.as_deref(),
        Some("Updated 1 min ago"),
        "age of the last success"
    );
}

#[test]
fn every_state_has_its_own_label() {
    let cases = [
        (ProbeState::Unreachable, "Unreachable"),
        (ProbeState::AuthRequired, "Authentication required"),
        (ProbeState::HostKeyUntrusted, "Host key not trusted"),
        (ProbeState::HostKeyChanged, "Host key changed"),
        (ProbeState::Unavailable, "Metrics unavailable"),
    ];
    for (state, text) in cases {
        let c = card_metrics(&snap(&failed(state, "x"), 0), s(1), &i18n()).unwrap();
        assert_eq!(c.status, text);
    }
    let mut stale = snap(&good(1.0, 1.0, 1.0), 0);
    stale.tick(s(1000), Duration::from_secs(60));
    assert_eq!(
        card_metrics(&stale, s(1000), &i18n()).unwrap().status,
        "Stale"
    );
}

#[test]
fn display_labels_are_shown_next_to_the_metrics() {
    let mut x = snap(&good(1.0, 1.0, 1.0), 0);
    for (label, text) in [
        (DisplayLabel::ReducedOnBattery, "Reduced on battery"),
        (DisplayLabel::PausedLowPower, "Paused: low-power mode"),
        (DisplayLabel::PausedByUser, "Paused"),
    ] {
        x.display_label = Some(label);
        let c = card_metrics(&x, s(1), &i18n()).unwrap();
        assert_eq!(c.label.as_deref(), Some(text));
        assert!(c.spoken.ends_with(text), "{}", c.spoken);
    }
}

#[test]
fn ages_read_in_the_largest_whole_unit() {
    let t = |secs| ago_text(Duration::from_secs(secs), &i18n());
    assert_eq!(
        [
            t(0),
            t(40),
            t(59),
            t(60),
            t(300),
            t(3599),
            t(3600),
            t(90_000)
        ],
        [
            "0 s", "40 s", "59 s", "1 min", "5 min", "59 min", "1 h", "1 d"
        ]
    );
}

#[test]
fn uptime_reads_as_days_hours_minutes_or_seconds() {
    let t = |secs| uptime_text(secs, &i18n());
    assert_eq!(t(864_000.0), "10 d 0 h");
    assert_eq!(t(3.0 * 3600.0 + 125.0), "3 h 2 min");
    assert_eq!(t(300.0), "5 min");
    assert_eq!(t(42.9), "42 s");
}

#[test]
fn list_rows_show_numbers_and_the_status_label() {
    let x = snap(&good(12.0, 63.0, 41.0), 100);
    let now = s(130);
    let cell = |c| cell_text(Some(&x), c, now, &i18n());
    assert_eq!(cell(ColumnId::Cpu), "12%");
    assert_eq!(cell(ColumnId::Memory), "63%");
    assert_eq!(cell(ColumnId::Disk), "41%");
    assert_eq!(cell(ColumnId::Load), "0.42");
    assert_eq!(cell(ColumnId::Uptime), "10 d 0 h");
    assert_eq!(cell(ColumnId::Updated), "30 s");
    assert_eq!(cell(ColumnId::Status), "OK");
    assert_eq!(cell(ColumnId::Alias), "", "not a metric column");
    let hot = snap(&good(99.0, 1.0, 1.0), 0);
    assert_eq!(
        cell_text(Some(&hot), ColumnId::Status, s(1), &i18n()),
        "Over threshold: CPU"
    );
}

#[test]
fn metric_cells_are_empty_when_metrics_are_off() {
    assert_eq!(cell_text(None, ColumnId::Cpu, s(0), &i18n()), "");
    assert_eq!(
        cell_text(Some(&Snapshot::disabled()), ColumnId::Status, s(0), &i18n()),
        ""
    );
}

#[test]
fn missing_values_show_a_dash() {
    let partial = Outcome::Success(BTreeMap::from([(MetricKind::Cpu, 5.0)]));
    let x = snap(&partial, 0);
    assert_eq!(cell_text(Some(&x), ColumnId::Memory, s(1), &i18n()), NONE);
    assert_eq!(cell_text(Some(&x), ColumnId::Cpu, s(1), &i18n()), "5%");
}

#[test]
fn details_list_every_value_the_last_attempt_and_the_last_error() {
    let mut x = snap(&good(10.0, 20.0, 30.0), 100);
    x.record(
        &failed(
            ProbeState::Unreachable,
            "127.0.0.1:2299: Connection refused",
        ),
        stamp(160),
        &Thresholds::default(),
    );
    let rows = details_rows(&x, s(170), &i18n());
    let get = |id: &str| {
        rows.iter()
            .find(|r| r.label_id == id)
            .map(|r| r.value.as_str())
    };
    assert_eq!(get("details-metrics-state"), Some("Unreachable"));
    assert_eq!(get("details-metrics-cpu"), Some("10%"));
    assert_eq!(get("details-metrics-memory"), Some("20%"));
    assert_eq!(get("details-metrics-disk"), Some("30%"));
    assert_eq!(get("details-metrics-load"), Some("0.42"));
    assert_eq!(get("details-metrics-uptime"), Some("10 d 0 h"));
    assert_eq!(
        get("details-metrics-error"),
        Some("127.0.0.1:2299: Connection refused")
    );
    assert!(
        get("details-metrics-collected")
            .unwrap()
            .contains("Updated 1 min ago")
    );
    assert!(get("details-metrics-attempted").is_some());
    assert_eq!(details_rows(&Snapshot::disabled(), s(0), &i18n()).len(), 0);
}

fn scopes(n: usize) -> Vec<HostScope> {
    (0..n)
        .map(|i| HostScope {
            alias: format!("h{i}"),
            groups: Vec::new(),
        })
        .collect()
}

fn on() -> MetricsSettings {
    MetricsSettings {
        enabled: true,
        ..MetricsSettings::default()
    }
}

#[test]
fn the_summary_counts_hosts_by_category_and_names_those_needing_attention() {
    let mut hub = MetricsHub::new();
    hub.apply(s(0), &on(), &scopes(5), PowerState::default());
    let wall = SystemTime::UNIX_EPOCH;
    let results = [
        ("h0", good(10.0, 10.0, 10.0)),
        ("h1", good(99.0, 10.0, 10.0)),
        ("h2", failed(ProbeState::Unreachable, "down")),
        ("h3", failed(ProbeState::HostKeyChanged, "changed")),
    ];
    for (a, o) in &results {
        hub.complete(a, o, s(1), wall);
    }
    let text = summary_text(&hub.frame(s(2)), &i18n());
    assert_eq!(
        text,
        "Metrics for 5 hosts: 1 with a changed host key, 1 unreachable, 1 over a threshold, \
         1 OK, 1 waiting for the first update. Needs attention (3): h1, h2, h3."
    );
    assert_eq!(
        summary_text(&Frame::default(), &i18n()),
        "Metrics are off for all hosts."
    );
}

#[test]
fn only_enabled_hosts_have_snapshots_and_health_follows_the_fr010_order() {
    let mut hub = MetricsHub::new();
    let mut settings = MetricsSettings::default();
    settings.hosts.insert(
        "h1".into(),
        rooty_settings::settings::HostMetrics {
            enabled: Some(true),
            ..rooty_settings::settings::HostMetrics::default()
        },
    );
    settings.hosts.insert(
        "h2".into(),
        rooty_settings::settings::HostMetrics {
            enabled: Some(true),
            ..rooty_settings::settings::HostMetrics::default()
        },
    );
    hub.apply(s(0), &settings, &scopes(4), PowerState::default());
    let frame = hub.frame(s(0));
    assert!(frame.is_on("h1") && frame.is_on("h2"));
    assert!(!frame.is_on("h0") && !frame.is_on("h3"));
    assert_eq!(frame.health("h0").class, HealthClass::Off);
    let wall = SystemTime::UNIX_EPOCH;
    hub.complete("h1", &good(95.0, 10.0, 10.0), s(1), wall);
    hub.complete("h2", &failed(ProbeState::Unreachable, "x"), s(1), wall);
    let frame = hub.frame(s(2));
    assert!(
        frame.health("h2").class < frame.health("h1").class,
        "unreachable ranks above over-threshold"
    );
    assert_eq!(frame.health("h1").class, HealthClass::OverThreshold);
    assert_eq!(frame.health("h1").usage_pct, Some(95.0));
    assert_eq!(frame.metric("h1", ColumnId::Cpu), Some(95.0));
    assert_eq!(frame.metric("h0", ColumnId::Cpu), None);
}
