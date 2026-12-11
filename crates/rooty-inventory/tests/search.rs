//! T049: fuzzy matching and ranking tiers (FR-009).
#![allow(clippy::unwrap_used)]

mod common;

use common::from_text;
use rooty_inventory::search::{SearchIndex, Tier, is_subsequence};

fn ids(inv: &rooty_inventory::Inventory, idx: &[usize]) -> Vec<String> {
    idx.iter().map(|&i| inv.hosts[i].id.clone()).collect()
}

const CONFIG: &str = "\
Host web-prod-01\n  HostName 10.0.0.1\n  #rooty:tags prod\n\
Host web\n  HostName web.example.com\n\
Host webmail\n  HostName mail.example.com\n\
Host db\n  HostName db.example.com\n  User webadmin\n\
Host cache\n  #rooty:tags Web\n";

#[test]
fn subsequence_matching() {
    assert!(is_subsequence("prd", "web-prod-01"));
    assert!(!is_subsequence("dpr", "web-prod-01"));
    assert!(is_subsequence("", "x"));
}

#[test]
fn words_must_each_match_some_field_case_insensitively() {
    let inv = from_text(CONFIG);
    let mut s = SearchIndex::new(&inv.hosts);
    assert_eq!(
        ids(&inv, &s.search("PRD", |_| None).unwrap()),
        ["web-prod-01"]
    );
    assert_eq!(
        ids(&inv, &s.search("web prod", |_| None).unwrap()),
        ["web-prod-01"]
    );
    assert_eq!(
        ids(&inv, &s.search("db webadmin", |_| None).unwrap()),
        ["db"]
    );
    assert_eq!(s.search("zzz", |_| None), Some(vec![]));
    assert_eq!(s.search("   ", |_| None), None, "empty query: no filtering");
}

#[test]
fn tiers_exact_then_prefix_then_closeness() {
    let inv = from_text(CONFIG);
    let mut s = SearchIndex::new(&inv.hosts);
    let r = ids(&inv, &s.search("web", |_| None).unwrap());
    assert_eq!(r[0], "web", "exact alias first");
    assert_eq!(
        &r[1..3],
        ["web-prod-01", "webmail"],
        "alias prefixes next, ties by alias"
    );
    assert_eq!(r.len(), 5, "user and tag matches follow: {r:?}");
    assert_eq!(s.tier(1, "web"), Some(Tier::ExactAlias));
    assert_eq!(s.tier(0, "web"), Some(Tier::AliasPrefix));
    assert_eq!(s.tier(3, "web"), Some(Tier::Other));
}

#[test]
fn recency_breaks_ties_before_alias() {
    let inv = from_text(CONFIG);
    let mut s = SearchIndex::new(&inv.hosts);
    // webmail (index 2) was used more recently than web-prod-01 (index 0).
    let r = ids(&inv, &s.search("web", |i| (i == 2).then_some(100)).unwrap());
    assert_eq!(&r[..3], ["web", "webmail", "web-prod-01"]);
}
