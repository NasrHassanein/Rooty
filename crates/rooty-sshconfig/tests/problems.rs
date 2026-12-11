//! T048: problems carry file and line, and every valid host is still read (FR-006).
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use rooty_sshconfig::include::LoadOptions;
use rooty_sshconfig::{BlockKind, ConfigSet, ConfigSource, Severity};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/configs")
}

#[test]
fn broken_fixture_reports_each_problem_and_keeps_valid_hosts() {
    let set = ConfigSet::load(&LoadOptions {
        root: fixtures().join("broken.conf"),
        ssh_dir: fixtures(),
        home: fixtures(),
    });
    let mut found: Vec<(&str, usize, Severity)> = set
        .problems()
        .map(|p| (p.message_id, p.line_number, p.severity))
        .collect();
    found.sort_by_key(|f| f.1);
    assert_eq!(
        found,
        [
            ("problem-tag-outside-host", 3, Severity::Warning),
            ("problem-bad-value", 6, Severity::Warning),
            ("problem-unknown-keyword", 7, Severity::Warning),
            ("problem-missing-argument", 8, Severity::Warning),
        ]
    );
    assert!(set.problems().all(|p| p.path.ends_with("broken.conf")));
    let hosts: Vec<&BlockKind> = set.blocks.iter().map(|b| &b.kind).collect();
    assert!(hosts.contains(&&BlockKind::Host {
        patterns: vec!["good-1".into()]
    }));
    assert!(hosts.contains(&&BlockKind::Host {
        patterns: vec!["good-2".into()]
    }));
    assert_eq!(
        set.resolve("good-1").effective.port,
        22,
        "invalid port is not used"
    );
    assert_eq!(
        set.resolve("good-2").effective.hostname,
        "good2.example.com"
    );
}

#[test]
fn unterminated_quote_is_an_error_and_tag_in_match_is_reported() {
    let src = ConfigSource::parse(
        Path::new("/x/config"),
        b"Host a\n  ProxyCommand \"nc\nMatch all\n  #rooty:tags t\n",
    );
    assert_eq!(src.problems.len(), 1);
    assert_eq!(
        (src.problems[0].message_id, src.problems[0].severity),
        ("problem-unterminated-quote", Severity::Error)
    );
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config"), "Match all\n  #rooty:tags t\n").unwrap();
    let set = ConfigSet::load(&LoadOptions {
        root: dir.path().join("config"),
        ssh_dir: dir.path().into(),
        home: dir.path().into(),
    });
    assert_eq!(
        set.problems().next().unwrap().message_id,
        "problem-tag-outside-host"
    );
}

#[test]
fn tag_lines_are_normalized_per_contract() {
    use rooty_sshconfig::parser::{normalize_tags, tag_line_list};
    assert_eq!(normalize_tags(" prod, web").0, ["prod", "web"]);
    assert_eq!(normalize_tags("  Prod,web,, prod ").0, ["Prod", "web"]);
    assert_eq!(tag_line_list("#rooty:tags"), Some(""));
    assert_eq!(tag_line_list("  #rooty:tags a"), Some(" a"));
    assert_eq!(tag_line_list("# rooty:tags prod"), None);
    assert_eq!(tag_line_list("#rooty:tagsx"), None);
    let long = "x".repeat(65);
    let (tags, too_long) = normalize_tags(&format!("ok, {long}"));
    assert_eq!((tags, too_long), (vec!["ok".to_owned()], vec![long]));
}

#[test]
fn unknown_keyword_but_known_vendor_keywords_are_fine() {
    let src = ConfigSource::parse(
        Path::new("c"),
        b"Host a\n  UseKeychain yes\n  GSSAPIKeyExchange no\n  Bogus 1\n",
    );
    let ids: Vec<_> = src
        .problems
        .iter()
        .map(|p| (p.message_id, p.line_number))
        .collect();
    assert_eq!(ids, [("problem-unknown-keyword", 4)]);
}
