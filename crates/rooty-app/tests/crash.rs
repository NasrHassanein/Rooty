//! Crash reports (FR-030, FR-031): off unless chosen, a fixed set of fields, nothing that
//! identifies the user.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use rooty_app::crash::{
    MAX_PENDING, Redactions, Report, may_collect, pending, redact, store_pending,
};
use rooty_settings::settings::CrashReports;

fn who() -> Redactions {
    Redactions {
        home: PathBuf::from("/home/alice"),
        user: "alice".into(),
        hosts: vec!["db".into(), "db.corp.example.com".into(), "bastion".into()],
    }
}

const TRACE: &str = "   0: rooty_app::views::root::RootView::new\n             at /home/alice/src/rooty/crates/rooty-app/src/views/root.rs:120:9\n   1: std::panicking::begin_panic\n   2: rooty_app::connect::to_db.corp.example.com\n  not a frame line\n";

#[test]
fn nothing_is_collected_until_the_user_says_yes() {
    assert!(!may_collect(CrashReports::Unset));
    assert!(!may_collect(CrashReports::Off));
    assert!(may_collect(CrashReports::On));
    assert_eq!(
        CrashReports::default(),
        CrashReports::Unset,
        "off by default"
    );
}

#[test]
fn a_report_is_not_kept_unless_on() {
    let dir = tempfile::tempdir().unwrap();
    let report = Report::from_panic("0.1.0", Some(("crates/a/src/b.rs", 3)), TRACE, &who());
    for choice in [CrashReports::Unset, CrashReports::Off] {
        assert_eq!(store_pending(dir.path(), choice, &report, 1).unwrap(), None);
    }
    assert_eq!(pending(dir.path()).len(), 0);
    let path = store_pending(dir.path(), CrashReports::On, &report, 1)
        .unwrap()
        .unwrap();
    assert!(path.is_file());
    assert_eq!(pending(dir.path()), [path]);
}

#[test]
fn a_report_has_exactly_the_allowed_fields() {
    let report = Report::from_panic(
        "0.1.0",
        Some(("/home/alice/src/rooty/crates/rooty-app/src/x.rs", 7)),
        TRACE,
        &who(),
    );
    let json: serde_json::Value = serde_json::from_str(&report.to_json()).unwrap();
    let mut keys: Vec<&str> = json
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["app_version", "arch", "frames", "location", "os"]);
    assert_eq!(json["app_version"], "0.1.0");
    assert_eq!(json["os"], std::env::consts::OS);
    assert_eq!(
        json["location"], "crates/rooty-app/src/x.rs:7",
        "never an absolute path"
    );
}

#[test]
fn frames_are_function_names_only() {
    let report = Report::from_panic("0.1.0", None, TRACE, &who());
    assert_eq!(report.location, None);
    assert_eq!(report.frames.len(), 3);
    assert_eq!(report.frames[0], "rooty_app::views::root::RootView::new");
    assert!(
        report
            .frames
            .iter()
            .all(|f| !f.contains("/home") && !f.contains(".rs"))
    );
}

#[test]
fn user_home_hosts_and_addresses_are_removed() {
    let r = who();
    let text = "open /home/alice/.ssh/config for alice@db.corp.example.com via bastion at 10.0.12.7:22 and 192.168.1.1";
    let out = redact(text, &r);
    for secret in [
        "alice",
        "/home",
        "db.corp",
        "bastion",
        "10.0.12.7",
        "192.168.1.1",
    ] {
        assert!(!out.contains(secret), "{secret} in {out}");
    }
    assert!(out.contains("<host>") && out.contains("<address>") && out.contains("<user>"));
    // Version-like numbers are not addresses.
    assert_eq!(redact("version 1.2.3 build 4", &r), "version 1.2.3 build 4");
    // A host name is removed whole, not just its first part.
    assert!(!redact("x db.corp.example.com y", &r).contains("corp"));
}

#[test]
fn no_reported_field_carries_the_users_identity() {
    let r = who();
    let report = Report::from_panic("0.1.0", Some(("/home/alice/crates/x.rs", 1)), TRACE, &r);
    let json = report.to_json();
    for secret in ["alice", "db.corp.example.com", "bastion"] {
        assert!(!json.contains(secret), "{secret} in {json}");
    }
}

#[test]
fn only_the_newest_few_unsent_reports_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let report = Report::from_panic("0.1.0", None, TRACE, &who());
    for n in 0..(MAX_PENDING as u64 + 3) {
        store_pending(dir.path(), CrashReports::On, &report, n).unwrap();
    }
    let kept = pending(dir.path());
    assert_eq!(kept.len(), MAX_PENDING);
    assert!(
        kept[0].to_string_lossy().contains("000000000003"),
        "{kept:?}"
    );
}

#[test]
fn a_frame_outside_the_allow_list_is_dropped_not_sent() {
    use rooty_app::crash::{DROPPED_FRAME, MAX_FRAME_LEN, frame_allowed};
    assert!(frame_allowed("rooty_app::views::root::RootView::new"));
    assert!(frame_allowed(
        "<alloc::vec::Vec<T> as core::ops::Drop>::drop"
    ));
    assert!(frame_allowed("rooty_app::main::{{closure}}"));
    for bad in [
        "",
        "/home/bob/x",
        "C:\\Users\\bob\\x",
        "bob@example.org",
        "key=hunter2",
        "say \"hello\"",
        &"a".repeat(MAX_FRAME_LEN + 1),
    ] {
        assert!(!frame_allowed(bad), "{bad:?}");
    }
    // Something the deny-list does not know (a user name that is not configured) still cannot pass.
    let trace = "   0: ok::frame\n   1: secret=/srv/bob/key\n";
    let report = Report::from_panic("0.1.0", None, trace, &who());
    assert_eq!(report.frames, ["ok::frame", DROPPED_FRAME]);
}

#[test]
fn version_and_location_must_be_plain() {
    let report = Report::from_panic(
        "0.1.0 bob@host",
        Some(("/x/crates/a b/c.rs", 3)),
        TRACE,
        &who(),
    );
    assert_eq!(report.app_version, "unknown");
    assert_eq!(report.location, None);
    let ok = Report::from_panic("1.2.3-rc.1+7", Some(("crates/a/b.rs", 3)), TRACE, &who());
    assert_eq!(ok.app_version, "1.2.3-rc.1+7");
    assert_eq!(ok.location.as_deref(), Some("crates/a/b.rs:3"));
}
