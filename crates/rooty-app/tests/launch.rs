//! T085: launch requests — command-line aliases, `rooty://open/<alias>` validation, mandatory
//! confirmation for links, unknown-alias notice (FR-033a; contracts/single-instance.md).
#![allow(clippy::unwrap_used)]

use rooty_app::launch::{Action, LinkRejected, handle, parse_args, parse_link};
use rooty_app::single_instance::{MAX_HOSTS, Request, Source};

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn command_line_aliases() {
    for form in [&["web1", "db"][..], &["--open", "web1", "db"]] {
        let l = parse_args(&args(form));
        assert_eq!(
            l.request,
            Request::activate(Source::Cli, vec!["web1".into(), "db".into()])
        );
        assert_eq!(l.rejected_link, None);
    }
    assert_eq!(parse_args(&[]).request.source, Source::None);
    let many: Vec<String> = (0..60).map(|i| format!("h{i}")).collect();
    let l = parse_args(&many);
    assert_eq!(l.request.hosts.len(), MAX_HOSTS);
    assert!(l.request.validate().is_ok());
}

#[test]
fn links_must_be_exactly_rooty_open_alias() {
    assert_eq!(parse_link("rooty://open/web1"), Ok("web1".into()));
    assert_eq!(parse_link("rooty://open/db.stg"), Ok("db.stg".into()));
    assert_eq!(parse_link("rooty://open/my%20host"), Ok("my host".into()));
    assert_eq!(
        parse_link("ROOTY://open/web1"),
        Ok("web1".into()),
        "schemes are case-insensitive"
    );
    for bad in [
        "rooty://open/",
        "rooty://open",
        "rooty://open/a/b",
        "rooty://open/a?x=1",
        "rooty://open/a#f",
        "rooty://user@open/a",
        "rooty://open:22/a",
        "rooty://connect/a",
        "rooty://open/%2Fetc",
        "rooty://open/%0Aevil",
        "rooty://open/%ff",
        "rooty://open/%zz",
    ] {
        assert_eq!(parse_link(bad), Err(LinkRejected::BadForm), "{bad}");
    }
    assert_eq!(
        parse_link("https://open/a"),
        Err(LinkRejected::NotARootyLink)
    );
    assert_eq!(parse_link("not a url"), Err(LinkRejected::NotARootyLink));
}

#[test]
fn a_link_argument_is_the_whole_request() {
    let l = parse_args(&args(&["rooty://open/web1"]));
    assert_eq!(
        l.request,
        Request::activate(Source::Link, vec!["web1".into()])
    );
    assert!(l.request.validate().is_ok());
    let l = parse_args(&args(&["db", "rooty://open/web1"]));
    assert_eq!(
        l.request.hosts,
        ["web1"],
        "aliases next to a link are ignored"
    );
    let l = parse_args(&args(&["rooty://open/a?b"]));
    assert_eq!(
        (l.request.source, l.rejected_link),
        (Source::None, Some(LinkRejected::BadForm))
    );
    let l = parse_args(&args(&["rooty://open/a", "rooty://open/b"]));
    assert_eq!(l.rejected_link, Some(LinkRejected::SeveralLinks));
}

#[test]
fn links_always_confirm_and_unknown_aliases_are_reported() {
    let lookup = |a: &str| (a == "web1").then(|| "web1.prod.example.com".to_owned());
    let h = handle(
        &Request::activate(Source::Link, vec!["web1".into()]),
        lookup,
    );
    assert_eq!(
        h.actions,
        [Action::Confirm {
            alias: "web1".into(),
            hostname: "web1.prod.example.com".into()
        }]
    );
    let h = handle(
        &Request::activate(Source::Cli, vec!["web1".into(), "nope".into()]),
        lookup,
    );
    assert_eq!(
        h.actions,
        [Action::Connect("web1".into())],
        "the command line connects without asking"
    );
    assert_eq!(h.unknown, ["nope"]);
    let h = handle(
        &Request::activate(Source::Link, vec!["web*".into()]),
        lookup,
    );
    assert_eq!(
        (h.actions.len(), h.unknown.len()),
        (0, 1),
        "patterns are not concrete hosts"
    );
}
