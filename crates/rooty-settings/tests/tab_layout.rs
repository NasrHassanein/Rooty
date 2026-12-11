//! T080: tab layout save and restore; removed hosts skipped; tabs whose host left the config
//! are not saved (FR-017d, FR-017h).
#![allow(clippy::unwrap_used)]

use std::time::SystemTime;

use rooty_fsutil::time::parse_rfc3339;
use rooty_settings::tab_layout::{OpenTab, RestorePlan, TabLayout};

fn tab(host: &str, in_config: bool) -> OpenTab {
    OpenTab {
        host: host.into(),
        host_in_config: in_config,
    }
}

fn now() -> SystemTime {
    parse_rfc3339("2026-12-11T10:15:00Z").unwrap()
}

#[test]
fn the_contract_example_round_trips() {
    let text = "saved_at = \"2026-12-11T10:15:00Z\"\nactive_index = 1\ntabs = [ { host = \"web1\" }, { host = \"db.stg\" } ]\n";
    let l = TabLayout::from_table(&text.parse().unwrap());
    assert_eq!(l.tabs, ["web1", "db.stg"]);
    assert_eq!(l.active_index, 1);
    assert_eq!(l.saved_at, Some(now()));
    let again = TabLayout::from_table(&toml::to_string(&l.to_table()).unwrap().parse().unwrap());
    assert_eq!(again, l);
}

#[test]
fn bad_entries_and_indexes_are_tolerated() {
    let text = "active_index = 7\ntabs = [ { host = \"a\" }, { nope = 1 }, { host = \"\" } ]\n";
    let l = TabLayout::from_table(&text.parse().unwrap());
    assert_eq!(
        (l.tabs.as_slice(), l.active_index),
        (&["a".to_owned()][..], 0)
    );
    assert_eq!(TabLayout::from_table(&toml::Table::new()).tabs.len(), 0);
}

#[test]
fn tabs_whose_host_left_the_config_are_not_saved() {
    let open = [tab("a", true), tab("gone", false), tab("c", true)];
    let l = TabLayout::from_open(&open, 2, now());
    assert_eq!(
        (l.tabs.clone(), l.active_index),
        (vec!["a".to_owned(), "c".to_owned()], 1)
    );
    // The active tab itself is not saved: its neighbour before it becomes active.
    assert_eq!(TabLayout::from_open(&open, 1, now()).active_index, 0);
    assert_eq!(
        TabLayout::from_open(&[tab("x", false)], 0, now()).active_index,
        0
    );
    assert_eq!(TabLayout::from_open(&[], 0, now()).tabs.len(), 0);
}

#[test]
fn restore_reopens_known_hosts_and_lists_the_rest_as_skipped() {
    let l = TabLayout {
        saved_at: Some(now()),
        tabs: vec!["a".into(), "old".into(), "c".into()],
        active_index: 2,
    };
    let plan = l.restore_plan(&|h: &str| h != "old");
    assert_eq!(
        plan,
        RestorePlan {
            reopen: vec!["a".into(), "c".into()],
            skipped: vec!["old".into()],
            active: 1
        }
    );
    let none = l.restore_plan(&|_: &str| false);
    assert_eq!((none.reopen.len(), none.skipped.len()), (0, 3));
    assert!(!none.is_empty(), "the offer still lists what was skipped");
    let empty = TabLayout::from_open(&[], 0, now()).restore_plan(&|_: &str| true);
    assert!(empty.is_empty());
}
