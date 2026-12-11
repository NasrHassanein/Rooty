//! T047: host extraction against reference.expected.toml (FR-003, FR-004; SC-002).
#![allow(clippy::unwrap_used)]

mod common;

use common::{fixtures, from_text, reference};
use rooty_sshconfig::HostKeyPolicy;

#[test]
fn reference_hosts_match_expected_file() {
    let expected: toml::Table = std::fs::read_to_string(fixtures().join("reference.expected.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let inv = reference();
    let want = expected["host"].as_array().unwrap();
    let got_ids: Vec<&str> = inv.hosts.iter().map(|h| h.id.as_str()).collect();
    let want_ids: Vec<&str> = want.iter().map(|h| h["id"].as_str().unwrap()).collect();
    assert_eq!(got_ids, want_ids, "exactly these hosts, in config order");
    let strs = |v: &toml::Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_owned())
            .collect()
    };
    for (h, w) in inv.hosts.iter().zip(want) {
        let id = &h.id;
        assert_eq!(h.aliases, strs(&w["aliases"]), "{id}");
        assert_eq!(
            h.effective.hostname,
            w["hostname"].as_str().unwrap(),
            "{id}"
        );
        assert_eq!(h.effective.user.as_deref(), w["user"].as_str(), "{id}");
        assert_eq!(
            i64::from(h.effective.port),
            w["port"].as_integer().unwrap(),
            "{id}"
        );
        assert_eq!(h.effective.proxy_jump, strs(&w["proxy_jump"]), "{id}");
        assert_eq!(
            h.tags.iter().map(|t| t.name.clone()).collect::<Vec<_>>(),
            strs(&w["tags"]),
            "{id}"
        );
        assert!(
            h.source.path.ends_with(w["source"].as_str().unwrap()),
            "{id}"
        );
        assert_eq!(
            h.match_dependent,
            w["match_dependent"].as_bool().unwrap(),
            "{id}"
        );
    }
}

#[test]
fn reference_problems() {
    let inv = reference();
    let find = |id: &str| inv.problems.iter().find(|p| p.message_id == id).unwrap();
    let missing = find("problem-include-missing");
    assert_eq!(
        (missing.line_number, missing.args[0].1.as_str()),
        (6, "includes/missing.conf")
    );
    let dup = find("problem-duplicate-alias");
    assert_eq!(dup.line_number, 57);
    assert_eq!(
        dup.args,
        [("alias", "web1".to_owned()), ("first_line", "8".to_owned())]
    );
    assert!(dup.path.ends_with("reference.conf"));
}

#[test]
fn wildcards_never_become_hosts_and_mixed_blocks_are_marked() {
    let inv = reference();
    assert!(
        inv.hosts
            .iter()
            .all(|h| h.aliases.iter().all(|a| !a.contains(['*', '?', '!'])))
    );
    let mixed = inv.get("mixed-a").unwrap();
    assert!(mixed.shares_block_with_patterns);
    assert!(!inv.get("web1").unwrap().shares_block_with_patterns);
    let web1 = inv.get("web1").unwrap();
    assert_eq!(web1.source.lines, 8..=10);
}

#[test]
fn partly_duplicated_block_keeps_its_new_names() {
    let inv = from_text("Host a\nHost A b\n  #rooty:tags x\n  #rooty:tags X, y\n");
    let ids: Vec<_> = inv
        .hosts
        .iter()
        .map(|h| (h.id.as_str(), h.aliases.clone()))
        .collect();
    assert_eq!(
        ids,
        [("a", vec!["a".to_owned()]), ("b", vec!["b".to_owned()])]
    );
    let tags: Vec<_> = inv
        .get("b")
        .unwrap()
        .tags
        .iter()
        .map(|t| t.name.as_str())
        .collect();
    assert_eq!(
        tags,
        ["x", "y"],
        "tag lines merged, de-duplicated case-insensitively"
    );
    assert_eq!(inv.problems.len(), 1);
}

#[test]
fn host_key_policy_is_on_the_host() {
    let inv = from_text("Host a\n  StrictHostKeyChecking accept-new\nHost b\n");
    assert_eq!(
        inv.get("a").unwrap().host_key_policy,
        HostKeyPolicy::AcceptNew
    );
    assert_eq!(inv.get("b").unwrap().host_key_policy, HostKeyPolicy::Strict);
}
