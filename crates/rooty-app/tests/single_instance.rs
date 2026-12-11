//! T024: single instance (contracts/single-instance.md; FR-033).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use rooty_app::single_instance::{
    INFO_FILE, InstanceInfo, LOCK_FILE, MAX_REQUEST_BYTES, Request, Setup, Source, Startup, start,
};

fn setup(root: &Path, session: Option<&str>) -> Setup {
    Setup {
        state_dir: root.join("state"),
        runtime_dir: root.join("run"),
        os_session: session.map(str::to_owned),
        user: format!("test{}", std::process::id()),
    }
}

/// A short temporary folder, so socket paths stay under the Unix limit.
fn short_tempdir() -> tempfile::TempDir {
    let base = if cfg!(unix) {
        std::path::PathBuf::from("/tmp")
    } else {
        std::env::temp_dir()
    };
    tempfile::Builder::new()
        .prefix("ry")
        .tempdir_in(base)
        .unwrap()
}

fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).map_or_else(
        |_| Vec::new(),
        |r| {
            r.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        },
    );
    v.sort();
    v
}

#[test]
fn request_validation() {
    let ok = r#"{"v":1,"kind":"activate","source":"cli","hosts":["web1","db.stg"]}"#;
    assert_eq!(Request::parse(ok).unwrap().hosts, ["web1", "db.stg"]);
    assert!(Request::parse(r#"{"v":1,"kind":"activate","source":"none","hosts":[]}"#).is_ok());

    let bad = [
        r#"{"v":2,"kind":"activate","source":"cli","hosts":[]}"#,
        r#"{"v":1,"kind":"quit","source":"cli","hosts":[]}"#,
        r#"{"v":1,"kind":"activate","source":"web","hosts":[]}"#,
        r#"{"v":1,"kind":"activate","source":"link","hosts":[]}"#,
        r#"{"v":1,"kind":"activate","source":"link","hosts":["a","b"]}"#,
        r#"{"v":1,"kind":"activate","source":"cli","hosts":[""]}"#,
        r#"{"v":1,"kind":"activate","source":"cli","hosts":["a\u0007b"]}"#,
        r#"{"v":1,"kind":"activate","source":"cli","hosts":[],"extra":1}"#,
        "not json",
    ];
    for b in bad {
        assert!(Request::parse(b).is_err(), "{b}");
    }
    let long = "x".repeat(256);
    assert!(
        Request::activate(Source::Cli, vec![long])
            .validate()
            .is_err()
    );
    assert!(
        Request::activate(Source::Cli, vec!["x".repeat(255)])
            .validate()
            .is_ok()
    );
    let many: Vec<String> = (0..51).map(|i| format!("h{i}")).collect();
    assert!(Request::activate(Source::Cli, many).validate().is_err());
    let huge = format!(
        r#"{{"v":1,"kind":"activate","source":"none","hosts":[],"pad":"{}"}}"#,
        "x".repeat(MAX_REQUEST_BYTES)
    );
    assert_eq!(Request::parse(&huge).unwrap_err(), "request too long");
}

#[test]
fn second_launch_forwards_to_the_running_instance() {
    let dir = short_tempdir();
    let s = setup(dir.path(), Some("7"));
    let Startup::Primary(primary) = start(&s, &Request::activate(Source::None, vec![])).unwrap()
    else {
        panic!("first launch must be primary")
    };

    let info: InstanceInfo =
        serde_json::from_slice(&fs::read(s.state_dir.join(INFO_FILE)).unwrap()).unwrap();
    assert_eq!(info.schema_version, 1);
    assert_eq!(info.pid, std::process::id());
    assert_eq!(info.os_session.as_deref(), Some("7"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&s.runtime_dir), 0o700);
        assert_eq!(mode(Path::new(&info.endpoint)), 0o600);
    }

    let state_before = listing(&s.state_dir);
    let run_before = listing(&s.runtime_dir);
    let t = Instant::now();
    let req = Request::activate(Source::Cli, vec!["web1".into(), "db".into()]);
    assert!(matches!(start(&s, &req).unwrap(), Startup::Forwarded));
    assert!(t.elapsed() < Duration::from_secs(2));
    let got = primary
        .requests()
        .recv_timeout(Duration::from_secs(2))
        .unwrap();
    assert_eq!(got, req);
    assert_eq!(
        listing(&s.state_dir),
        state_before,
        "second launch creates no file"
    );
    assert_eq!(listing(&s.runtime_dir), run_before);
    assert_eq!(state_before, [INFO_FILE, LOCK_FILE]);
}

#[test]
fn launch_from_another_session_is_refused() {
    let dir = short_tempdir();
    let Startup::Primary(primary) = start(
        &setup(dir.path(), Some("1")),
        &Request::activate(Source::None, vec![]),
    )
    .unwrap() else {
        panic!()
    };
    let other = setup(dir.path(), Some("2"));
    let req = Request::activate(Source::Cli, vec!["web1".into()]);
    assert!(matches!(
        start(&other, &req).unwrap(),
        Startup::OtherSession
    ));
    assert!(primary.requests().try_recv().is_err(), "nothing forwarded");
    // Unknown session on either side counts as the same session.
    assert!(matches!(
        start(&setup(dir.path(), None), &req).unwrap(),
        Startup::Forwarded
    ));
}

#[test]
fn no_reply_within_five_seconds_is_an_error() {
    let dir = short_tempdir();
    let s = setup(dir.path(), None);
    fs::create_dir_all(&s.state_dir).unwrap();
    // Hold the lock as a hung instance would, with a socket that is never answered.
    let lock = fs::File::create(s.state_dir.join(LOCK_FILE)).unwrap();
    lock.try_lock().unwrap();
    let endpoint = if cfg!(windows) {
        format!("rooty-hung-{}", std::process::id())
    } else {
        fs::create_dir_all(&s.runtime_dir).unwrap();
        s.runtime_dir
            .join("hung.sock")
            .to_string_lossy()
            .into_owned()
    };
    let name = {
        use interprocess::local_socket::prelude::*;
        #[cfg(windows)]
        {
            endpoint
                .clone()
                .to_ns_name::<interprocess::local_socket::GenericNamespaced>()
                .unwrap()
        }
        #[cfg(not(windows))]
        {
            std::path::PathBuf::from(&endpoint)
                .to_fs_name::<interprocess::local_socket::GenericFilePath>()
                .unwrap()
                .into_owned()
        }
    };
    let _listener = interprocess::local_socket::ListenerOptions::new()
        .name(name)
        .create_sync()
        .unwrap();
    let info = InstanceInfo {
        schema_version: 1,
        pid: 1,
        os_session: None,
        endpoint,
    };
    fs::write(
        s.state_dir.join(INFO_FILE),
        serde_json::to_vec(&info).unwrap(),
    )
    .unwrap();

    let t = Instant::now();
    let result = start(&s, &Request::activate(Source::None, vec![])).unwrap();
    let waited = t.elapsed();
    assert!(matches!(result, Startup::NotResponding(_)), "{result:?}");
    assert!(
        waited >= Duration::from_millis(4900) && waited < Duration::from_secs(7),
        "{waited:?}"
    );
}

#[test]
fn missing_instance_json_while_locked_is_not_responding() {
    let dir = short_tempdir();
    let s = setup(dir.path(), None);
    fs::create_dir_all(&s.state_dir).unwrap();
    let lock = fs::File::create(s.state_dir.join(LOCK_FILE)).unwrap();
    lock.try_lock().unwrap();
    let result = start(&s, &Request::activate(Source::None, vec![])).unwrap();
    assert!(matches!(result, Startup::NotResponding(_)), "{result:?}");
}

#[test]
fn invalid_request_gets_an_error_reply_and_is_not_delivered() {
    let dir = short_tempdir();
    let s = setup(dir.path(), None);
    let Startup::Primary(primary) = start(&s, &Request::activate(Source::None, vec![])).unwrap()
    else {
        panic!()
    };
    let bad = Request::activate(Source::Link, vec!["a".into(), "b".into()]);
    match start(&s, &bad).unwrap() {
        Startup::NotResponding(why) => assert!(why.contains("exactly one"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(primary.requests().try_recv().is_err());
}
