//! T109: grouping by tag and by domain (FR-011, FR-012; data-model.md `GroupNode`).
#![allow(clippy::unwrap_used)]

mod common;

use common::{fixtures, from_text, reference};
use rooty_inventory::grouping::{
    DomainPlace, GroupKey, GroupNode, domain_place, group, host_group_keys,
};
use rooty_settings::settings::Grouping;

fn ids(node: &GroupNode) -> Vec<&str> {
    node.hosts.iter().map(String::as_str).collect()
}

fn find<'a>(nodes: &'a [GroupNode], key: &GroupKey) -> &'a GroupNode {
    nodes
        .iter()
        .find(|n| &n.key == key)
        .unwrap_or_else(|| panic!("no group {key:?}"))
}

/// Follows a domain path down the tree.
fn path<'a>(nodes: &'a [GroupNode], fqdns: &[&str]) -> &'a GroupNode {
    let mut level = nodes;
    let mut found = None;
    for f in fqdns {
        let n = find(level, &GroupKey::Domain((*f).to_owned()));
        level = &n.children;
        found = Some(n);
    }
    found.unwrap()
}

#[test]
fn domain_place_follows_the_public_suffix_list() {
    let p = |h: &str| domain_place(h);
    let path = |v: &[&str]| DomainPlace::Domain(v.iter().map(|s| (*s).to_owned()).collect());
    assert_eq!(
        p("db1.prod.example.com"),
        path(&["example.com", "prod.example.com"])
    );
    assert_eq!(p("bastion.example.com"), path(&["example.com"]));
    assert_eq!(p("example.com"), path(&["example.com"]));
    assert_eq!(
        p("app1.staging.example.co.uk"),
        path(&["example.co.uk", "staging.example.co.uk"])
    );
    assert_eq!(
        p("A.Team.Example.COM."),
        path(&["example.com", "team.example.com"]),
        "case and a trailing dot do not matter"
    );
}

#[test]
fn unlisted_suffixes_use_the_last_label() {
    let p = |h: &str| domain_place(h);
    let path = |v: &[&str]| DomainPlace::Domain(v.iter().map(|s| (*s).to_owned()).collect());
    assert_eq!(p("web1.corp.internal"), path(&["corp.internal"]));
    assert_eq!(
        p("a.b.corp.internal"),
        path(&["corp.internal", "b.corp.internal"])
    );
    assert_eq!(p("db.lan"), path(&["lan"]));
    assert_eq!(p("nas.lan"), path(&["lan"]));
    assert_eq!(p("printer.home.arpa"), path(&["home.arpa"]));
    assert_eq!(p("box.local"), path(&["local"]));
}

#[test]
fn ips_and_single_labels_get_their_own_groups() {
    for ip in [
        "10.0.0.5",
        "192.168.1.1",
        "2001:db8::10",
        "[2001:db8::1]",
        "fe80::1%eth0",
    ] {
        assert_eq!(domain_place(ip), DomainPlace::IpAddress, "{ip}");
    }
    for name in ["nas", "localhost", "web1", ""] {
        assert_eq!(domain_place(name), DomainPlace::NoDomain, "{name:?}");
    }
}

#[test]
fn reference_domain_tree_matches_expected_file() {
    let expected: toml::Table = std::fs::read_to_string(fixtures().join("reference.expected.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let inv = reference();
    let shown: Vec<_> = inv.hosts.iter().collect();
    let tree = group(&inv, &shown, Grouping::Domain);
    for h in expected["host"].as_array().unwrap() {
        let id = h["id"].as_str().unwrap();
        let node = match &h["domain_group"] {
            toml::Value::String(s) if s == "ip" => find(&tree, &GroupKey::IpAddresses),
            toml::Value::String(s) if s == "nodomain" => find(&tree, &GroupKey::NoDomain),
            toml::Value::Array(a) => {
                let fqdns: Vec<&str> = a.iter().map(|v| v.as_str().unwrap()).collect();
                path(&tree, &fqdns)
            }
            other => panic!("bad domain_group {other:?}"),
        };
        assert!(ids(node).contains(&id), "{id} in {:?}", node.key);
    }
    let top: Vec<&GroupKey> = tree.iter().map(|n| &n.key).collect();
    assert_eq!(
        top,
        [
            &GroupKey::Domain("example.co.uk".into()),
            &GroupKey::Domain("example.com".into()),
            &GroupKey::Domain("example.net".into()),
            &GroupKey::Domain("example.org".into()),
            &GroupKey::IpAddresses,
            &GroupKey::NoDomain,
        ],
        "domains alphabetical, then IP addresses, then no domain"
    );
    let com = find(&tree, &GroupKey::Domain("example.com".into()));
    assert_eq!(
        ids(com),
        ["bastion"],
        "hosts sit at their deepest node only"
    );
    assert_eq!(com.label, "example.com");
    assert_eq!(
        com.children
            .iter()
            .map(|c| c.label.as_str())
            .collect::<Vec<_>>(),
        ["prod.example.com", "team.example.com"]
    );
    assert_eq!(com.host_count(), 4, "bastion, db1, api, team-a");
}

#[test]
fn reference_tag_groups_match_expected_file() {
    let expected: toml::Table = std::fs::read_to_string(fixtures().join("reference.expected.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let inv = reference();
    let shown: Vec<_> = inv.hosts.iter().collect();
    let groups = group(&inv, &shown, Grouping::Tags);
    let want_groups = expected["tag_groups"].as_table().unwrap();
    let want_labels = expected["tag_labels"].as_table().unwrap();
    for (key, want) in want_groups {
        let want: Vec<&str> = want
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let gk = if key == "untagged" {
            GroupKey::Untagged
        } else {
            GroupKey::Tag(key.clone())
        };
        let node = find(&groups, &gk);
        assert_eq!(ids(node), want, "{key}");
        if let Some(label) = want_labels.get(key) {
            assert_eq!(node.label, label.as_str().unwrap(), "{key}");
        }
        assert_eq!(node.children.len(), 0);
    }
    assert_eq!(groups.len(), want_groups.len());
    assert_eq!(
        groups.last().unwrap().key,
        GroupKey::Untagged,
        "untagged comes last"
    );
    let keys: Vec<_> = groups[..groups.len() - 1]
        .iter()
        .map(|n| n.key.persisted())
        .collect();
    let mut sorted = keys.clone();
    sorted.sort();
    assert_eq!(keys, sorted, "tag groups in alphabetical order");
}

#[test]
fn groups_follow_the_shown_hosts_and_their_order() {
    let inv =
        from_text("Host b\n  #rooty:tags x\nHost a\n  #rooty:tags X, y\nHost c\n  #rooty:tags y\n");
    let by_id = |id: &str| inv.get(id).unwrap();
    let shown = vec![by_id("a"), by_id("b")];
    let groups = group(&inv, &shown, Grouping::Tags);
    assert_eq!(groups.len(), 2, "no empty groups, no untagged group");
    assert_eq!(ids(&groups[0]), ["a", "b"], "in the order shown");
    assert_eq!(
        groups[0].label, "x",
        "label is the first spelling in config order, not in display order"
    );
    assert_eq!(ids(&groups[1]), ["a"]);
    assert_eq!(group(&inv, &shown, Grouping::None).len(), 0);
}

#[test]
fn group_keys_round_trip_through_their_persisted_form() {
    for k in [
        GroupKey::Tag("prod".into()),
        GroupKey::Untagged,
        GroupKey::Domain("example.com".into()),
        GroupKey::IpAddresses,
        GroupKey::NoDomain,
    ] {
        assert_eq!(GroupKey::parse(&k.persisted()), Some(k.clone()));
    }
    assert_eq!(GroupKey::Tag("prod".into()).persisted(), "tag:prod");
    assert_eq!(GroupKey::parse("bogus"), None);
}

#[test]
fn a_hosts_group_keys_run_from_the_deepest_domain_to_its_tags() {
    let inv = from_text(
        "Host web\n  HostName web.eu.example.com\n  #rooty:tags prod, Edge\n\
         Host plain\n  HostName 10.0.0.9\n\
         Host single\n  HostName intranet\n  #rooty:tags lab\n",
    );
    assert_eq!(
        host_group_keys(inv.get("web").unwrap()),
        [
            "domain:eu.example.com",
            "domain:example.com",
            "tag:prod",
            "tag:edge"
        ]
    );
    assert_eq!(host_group_keys(inv.get("plain").unwrap()), ["ip"]);
    assert_eq!(
        host_group_keys(inv.get("single").unwrap()),
        ["nodomain", "tag:lab"]
    );
}
