//! T054 (switcher part): one ranked list with the overview's matching; recency first when
//! empty; Enter returns the host (FR-009, FR-010a).
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::fmt::Write as _;

use rooty_app::config_watch::load;
use rooty_app::host_switcher::Switcher;

fn hosts(text: &str) -> (tempfile::TempDir, Vec<rooty_inventory::Host>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".ssh")).unwrap();
    std::fs::write(dir.path().join(".ssh/config"), text).unwrap();
    let inv = load(&dir.path().join(".ssh/config"), dir.path()).inventory;
    (dir, inv.hosts)
}

#[test]
fn empty_query_lists_recent_hosts_first_then_alias() {
    let (_d, h) = hosts("Host c\nHost a\nHost b\n");
    let s = Switcher::new(&h, HashMap::from([("b".into(), 2), ("c".into(), 1)]));
    assert_eq!(s.results(), ["b", "c", "a"]);
}

#[test]
fn typing_ranks_like_the_overview_and_enter_returns_the_host() {
    let (_d, h) = hosts("Host web-prod-01\nHost web\nHost db\n  User webadmin\n");
    let mut s = Switcher::new(&h, HashMap::new());
    s.set_query("web");
    assert_eq!(s.results(), ["web", "web-prod-01", "db"]);
    assert_eq!(s.confirm(), Some("web"));
    s.move_selection(1);
    assert_eq!(s.confirm(), Some("web-prod-01"));
    s.move_selection(-2);
    assert_eq!(s.confirm(), Some("db"), "wraps around");
    s.set_query("prd");
    assert_eq!(
        (s.results(), s.selected()),
        (vec!["web-prod-01"], 0),
        "selection resets"
    );
    s.set_query("zzz");
    assert_eq!(s.confirm(), None);
    s.move_selection(1);
}

#[test]
fn four_characters_reach_a_host_among_many() {
    let mut text = String::new();
    for i in 0..1000 {
        let _ = writeln!(text, "Host node-{i:04}");
    }
    text.push_str("Host gateway\n");
    let (_d, h) = hosts(&text);
    let mut s = Switcher::new(&h, HashMap::new());
    s.set_query("gate");
    assert_eq!(s.confirm(), Some("gateway"));
}
