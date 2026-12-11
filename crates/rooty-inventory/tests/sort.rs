//! T050: sort by alias, host name, health and list columns, with reversal (FR-010, FR-008a).
#![allow(clippy::unwrap_used)]

mod common;

use common::from_text;
use rooty_inventory::Host;
use rooty_inventory::sort::{Health, HealthClass, SortInputs, cmp_health, sort_hosts};
use rooty_settings::settings::{ColumnId, SortKey};

const CONFIG: &str = "Host b\n  HostName z.example.com\n  Port 2200\nHost A\n  HostName y.example.com\n  User u\nHost c\n  HostName x.example.com\n  #rooty:tags t\n";

fn sorted(key: SortKey, desc: bool, inputs: &SortInputs<'_>) -> Vec<String> {
    let inv = from_text(CONFIG);
    let mut order: Vec<usize> = (0..inv.hosts.len()).collect();
    sort_hosts(&inv.hosts, &mut order, key, desc, inputs);
    order.iter().map(|&i| inv.hosts[i].id.clone()).collect()
}

#[test]
fn alias_and_hostname_with_reversal() {
    let none = SortInputs::none();
    assert_eq!(
        sorted(SortKey::Alias, false, &none),
        ["A", "b", "c"],
        "case-insensitive"
    );
    assert_eq!(sorted(SortKey::Alias, true, &none), ["c", "b", "A"]);
    assert_eq!(sorted(SortKey::Hostname, false, &none), ["c", "A", "b"]);
}

#[test]
fn list_columns_and_missing_values_last() {
    let none = SortInputs::none();
    assert_eq!(
        sorted(SortKey::Column(ColumnId::Port), true, &none),
        ["b", "A", "c"]
    );
    assert_eq!(
        sorted(SortKey::Column(ColumnId::User), false, &none),
        ["A", "b", "c"]
    );
    assert_eq!(
        sorted(SortKey::Column(ColumnId::User), true, &none),
        ["A", "b", "c"],
        "no user stays last"
    );
    assert_eq!(
        sorted(SortKey::Column(ColumnId::Tags), false, &none),
        ["c", "A", "b"]
    );
    let cpu = |h: &Host, c: ColumnId| {
        (c == ColumnId::Cpu && h.id != "b").then(|| if h.id == "A" { 10.0 } else { 90.0 })
    };
    let inputs = SortInputs {
        health: &|_| Health::OFF,
        metric: &cpu,
    };
    assert_eq!(
        sorted(SortKey::Column(ColumnId::Cpu), true, &inputs),
        ["c", "A", "b"]
    );
}

#[test]
fn health_order_is_most_urgent_first() {
    use HealthClass::*;
    let h = |class, usage| Health {
        class,
        usage_pct: usage,
    };
    let mut v = vec![
        h(Off, None),
        h(Ok, Some(10.0)),
        h(Unavailable, None),
        h(Stale, None),
        h(OverThreshold, Some(80.0)),
        h(NeedsAttention, None),
        h(Ok, Some(50.0)),
        h(Unreachable, None),
        h(OverThreshold, Some(95.0)),
        h(KeyChanged, None),
    ];
    v.sort_by(cmp_health);
    let classes: Vec<_> = v.iter().map(|x| (x.class, x.usage_pct)).collect();
    assert_eq!(
        classes,
        [
            (KeyChanged, None),
            (Unreachable, None),
            (OverThreshold, Some(95.0)),
            (OverThreshold, Some(80.0)),
            (NeedsAttention, None),
            (Stale, None),
            (Ok, Some(50.0)),
            (Ok, Some(10.0)),
            (Unavailable, None),
            (Off, None),
        ]
    );
}

#[test]
fn equal_health_ties_by_alias() {
    let inputs = SortInputs {
        health: &|h: &Host| {
            if h.id == "c" {
                Health {
                    class: HealthClass::Unreachable,
                    usage_pct: None,
                }
            } else {
                Health::OFF
            }
        },
        metric: &|_, _| None,
    };
    assert_eq!(sorted(SortKey::Health, false, &inputs), ["c", "A", "b"]);
}

#[test]
fn view_state_header_activation_and_fallbacks() {
    use rooty_inventory::view_state::ViewState;
    use rooty_settings::settings::{ViewMode, ViewSettings};
    let mut v = ViewState::from_settings(&ViewSettings::default());
    v.view_mode = ViewMode::List;
    v.activate_column(ColumnId::Port);
    assert_eq!(
        (v.sort, v.sort_descending),
        (SortKey::Column(ColumnId::Port), false)
    );
    v.activate_column(ColumnId::Port);
    assert!(v.sort_descending);
    v.activate_column(ColumnId::User);
    assert_eq!(
        (v.sort, v.sort_descending),
        (SortKey::Column(ColumnId::User), false)
    );
    v.activate_column(ColumnId::Cpu);
    assert_eq!(
        v.effective_sort(false),
        SortKey::Alias,
        "metric column needs metrics"
    );
    v.view_mode = ViewMode::Cards;
    v.sort = SortKey::Column(ColumnId::Port);
    assert_eq!(
        v.effective_sort(true),
        SortKey::Alias,
        "columns only in list view"
    );
    v.sort = SortKey::Health;
    assert_eq!(v.effective_sort(false), SortKey::Alias);
    assert_eq!(v.effective_sort(true), SortKey::Health);
}
