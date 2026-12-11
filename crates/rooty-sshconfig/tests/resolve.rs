//! T046: effective settings ("first obtained value wins") and the FR-016c host-key policy.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use rooty_sshconfig::include::LoadOptions;
use rooty_sshconfig::resolve::{expand_hostname, host_key_policy};
use rooty_sshconfig::{ConfigSet, EffectiveSettings, HostKeyPolicy};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/configs")
}

fn load_text(text: &str) -> ConfigSet {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config"), text).unwrap();
    ConfigSet::load(&LoadOptions {
        root: dir.path().join("config"),
        ssh_dir: dir.path().to_owned(),
        home: dir.path().to_owned(),
    })
}

fn reference() -> ConfigSet {
    ConfigSet::load(&LoadOptions {
        root: fixtures().join("reference.conf"),
        ssh_dir: fixtures(),
        home: fixtures(),
    })
}

#[test]
fn reference_values_match_ssh_g() {
    let set = reference();
    let cases: &[(&str, &str, &str, u16, &[&str])] = &[
        ("team-a", "a.team.example.com", "defaultuser", 22, &[]),
        (
            "team-b",
            "10.0.0.5",
            "defaultuser",
            22,
            &["bastion", "team-a"],
        ),
        (
            "ops-console",
            "console.ops.example.net",
            "defaultuser",
            8022,
            &[],
        ),
        ("web1", "web1", "deploy", 22, &[]),
        ("db1", "db1.prod.example.com", "defaultuser", 2222, &[]),
        (
            "api.prod.example.com",
            "api.prod.example.com",
            "ops",
            2022,
            &[],
        ),
        ("bastion", "bastion.example.com", "jump", 22, &[]),
        (
            "app1",
            "app1.staging.example.co.uk",
            "defaultuser",
            22,
            &["bastion"],
        ),
        ("mixed-b", "mixed-b", "defaultuser", 2200, &[]),
        ("build1", "build1.ci.example.org", "defaultuser", 22, &[]),
    ];
    for (alias, host, user, port, jump) in cases {
        let r = set.resolve(alias);
        let e = &r.effective;
        assert_eq!(
            (e.hostname.as_str(), e.user.as_deref(), e.port),
            (*host, Some(*user), *port),
            "{alias}"
        );
        assert_eq!(e.proxy_jump, *jump, "{alias}");
        assert_eq!(e.server_alive_interval, Some(30));
    }
    assert!(set.resolve("build1").match_dependent);
    assert!(!set.resolve("web1").match_dependent);
    assert_eq!(
        set.resolve("api.prod.example.com").effective.identity_files,
        ["~/.ssh/id_api"]
    );
}

#[test]
fn first_value_wins_and_identity_files_accumulate() {
    let set = load_text(
        "User global\nHost a\n  Port 1\n  IdentityFile k1\nHost a\n  Port 2\n  User late\n  IdentityFile k2\nHost *\n  ProxyCommand nc %h %p\n  ProxyJump j\n",
    );
    let r = set.resolve("a");
    assert_eq!(
        (r.effective.user.as_deref(), r.effective.port),
        (Some("global"), 1)
    );
    assert_eq!(r.effective.identity_files, ["k1", "k2"]);
    assert!(r.effective.proxy_command);
    assert_eq!(
        r.effective.proxy_jump,
        Vec::<String>::new(),
        "first of ProxyCommand/ProxyJump wins"
    );
    let (key, line) = &r.origins[0];
    assert_eq!((key.as_str(), line.line), ("user", 0));
}

#[test]
fn negation_case_and_proxyjump_none() {
    let set = load_text(
        "Host *.EXAMPLE.com !db.example.com\n  User x\n  ProxyJump none\nHost *\n  ProxyJump hop\n",
    );
    assert_eq!(
        set.resolve("web.example.com").effective.user.as_deref(),
        Some("x")
    );
    assert_eq!(
        set.resolve("web.example.com").effective.proxy_jump,
        Vec::<String>::new()
    );
    assert_eq!(set.resolve("db.example.com").effective.proxy_jump, ["hop"]);
}

#[test]
fn match_blocks() {
    let set = load_text(
        "Match originalhost a\n  User from-match\nMatch host other\n  Port 9\nMatch user bob\n  Port 7\nMatch all\n  Port 5\n",
    );
    let a = set.resolve("a");
    assert_eq!(
        a.effective.user.as_deref(),
        Some("from-match"),
        "decidable match is applied"
    );
    assert_eq!(
        a.effective.port, 5,
        "`user` is decided at connect time; `all` applies"
    );
    assert!(a.match_dependent);
    let none = load_text("Match host other\n  Port 9\n");
    assert!(!none.resolve("a").match_dependent);
}

#[test]
fn hostname_tokens() {
    assert_eq!(expand_hostname("%h.lan", "nas"), "nas.lan");
    assert_eq!(expand_hostname("100%%", "x"), "100%");
}

fn policy(shkc: Option<&str>, ukhf: &[&str], khc: Option<&str>) -> HostKeyPolicy {
    host_key_policy(&EffectiveSettings {
        strict_host_key_checking: shkc.map(str::to_owned),
        user_known_hosts_files: ukhf.iter().map(|s| (*s).to_owned()).collect(),
        known_hosts_command: khc.map(str::to_owned),
        ..EffectiveSettings::default()
    })
}

#[test]
fn host_key_policy_follows_fr_016c_exactly() {
    use HostKeyPolicy::{AcceptNew, Off, Strict};
    assert_eq!(policy(Some("no"), &[], None), Off);
    assert_eq!(policy(Some("off"), &[], None), Off);
    assert_eq!(policy(None, &["/dev/null"], None), Off);
    assert_eq!(policy(None, &["NUL"], None), Off);
    assert_eq!(policy(None, &["/dev/null", "NUL"], None), Off);
    assert_eq!(policy(Some("ask"), &["/dev/null"], Some("cmd")), Off);
    assert_eq!(policy(Some("accept-new"), &[], None), AcceptNew);
    assert_eq!(policy(Some("accept-new"), &["/dev/null"], None), Off);
    // No other setting gives a marker.
    assert_eq!(policy(None, &[], None), Strict);
    assert_eq!(policy(Some("yes"), &[], None), Strict);
    assert_eq!(policy(Some("ask"), &[], None), Strict);
    assert_eq!(
        policy(None, &["/dev/null", "~/.ssh/known_hosts"], None),
        Strict
    );
    assert_eq!(policy(None, &[], Some("cmd")), Strict);
}

#[test]
fn relaxed_fixture() {
    let set = ConfigSet::load(&LoadOptions {
        root: fixtures().join("relaxed.conf"),
        ssh_dir: fixtures(),
        home: fixtures(),
    });
    let p = |a: &str| set.resolve(a).host_key_policy();
    assert_eq!(p("relaxed-no"), HostKeyPolicy::Off);
    assert_eq!(p("relaxed-acceptnew"), HostKeyPolicy::AcceptNew);
    assert_eq!(p("relaxed-devnull"), HostKeyPolicy::Off);
    assert_eq!(p("strict-default"), HostKeyPolicy::Strict);
}
