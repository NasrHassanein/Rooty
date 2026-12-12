//! Check, download, stage and apply, against the signed fixtures and a fake server
//! (FR-028; contracts/update-manifest.md).
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::io;
use std::path::PathBuf;

use rooty_app::update_flow::{
    Failure, Transport, apply_staged, check, download_and_stage, staged_path,
};
use rooty_app::updater::{Keys, Reject, UpdaterState, Version};

const BASE: &str = "https://updates.example.invalid/rooty/stable";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update")
}

fn read(name: &str) -> Vec<u8> {
    std::fs::read(dir().join(name)).unwrap()
}

fn keys() -> Keys {
    let text = |n: &str| String::from_utf8(read(n)).unwrap();
    Keys {
        current: text("current.pub"),
        backup: text("backup.pub"),
    }
}

struct Fake(HashMap<String, Vec<u8>>);

impl Transport for Fake {
    fn get(&self, url: &str) -> io::Result<Vec<u8>> {
        self.0
            .get(url)
            .cloned()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, url.to_owned()))
    }
}

fn server(manifest: &str) -> Fake {
    let ok: serde_json::Value = serde_json::from_slice(&read("ok-1.2.0.json")).unwrap();
    let url = ok["artifacts"]["linux-x86_64"]["url"]
        .as_str()
        .unwrap()
        .to_owned();
    Fake(HashMap::from([
        (
            format!("{BASE}/manifest.json"),
            read(&format!("{manifest}.json")),
        ),
        (
            format!("{BASE}/manifest.json.minisig"),
            read(&format!("{manifest}.json.minisig")),
        ),
        (url, read("artifact.bin")),
    ]))
}

#[test]
fn a_newer_signed_release_is_offered() {
    let v = check(
        &server("ok-1.2.0"),
        BASE,
        &keys(),
        &UpdaterState::default(),
        "1.0.0",
        "linux-x86_64",
    )
    .unwrap()
    .unwrap();
    assert_eq!(v.offer.version, Version(1, 2, 0));
}

#[test]
fn nothing_newer_is_not_an_error() {
    let r = check(
        &server("old-0.9.0"),
        BASE,
        &keys(),
        &UpdaterState::default(),
        "1.0.0",
        "linux-x86_64",
    );
    assert!(matches!(r, Ok(None)));
}

#[test]
fn a_forged_manifest_is_rejected_and_a_dead_server_is_a_network_failure() {
    let r = check(
        &server("same-by-other"),
        BASE,
        &keys(),
        &UpdaterState::default(),
        "1.0.0",
        "linux-x86_64",
    );
    assert!(matches!(r, Err(Failure::Rejected(Reject::BadSignature))));
    let r = check(
        &Fake(HashMap::new()),
        BASE,
        &keys(),
        &UpdaterState::default(),
        "1.0.0",
        "linux-x86_64",
    );
    assert!(matches!(r, Err(Failure::Network(_))));
}

#[test]
fn a_verified_download_is_staged_and_applied_on_the_next_start_keeping_the_old_file() {
    let data = tempfile::tempdir().unwrap();
    let net = server("ok-1.2.0");
    let mut state = UpdaterState::default();
    let v = check(&net, BASE, &keys(), &state, "1.0.0", "linux-x86_64")
        .unwrap()
        .unwrap();
    state = v.state.clone();
    let staged = download_and_stage(&net, &v.offer, &keys(), &mut state, data.path()).unwrap();
    assert_eq!(staged, staged_path(data.path(), Version(1, 2, 0)));
    assert_eq!(state.staged_version.as_deref(), Some("1.2.0"));

    let installed = data.path().join("Rooty.AppImage");
    std::fs::write(&installed, "old build").unwrap();
    let applied = apply_staged(&mut state, data.path(), &installed, "1.0.0").unwrap();
    assert_eq!(applied.as_deref(), Some("1.2.0"));
    assert_eq!(std::fs::read(&installed).unwrap(), read("artifact.bin"));
    assert_eq!(state.previous_version.as_deref(), Some("1.0.0"));
    assert_eq!(state.staged_version, None);
    let kept = rooty_app::update_guard::previous_file(data.path(), "1.0.0");
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "old build");
}

#[test]
fn a_tampered_download_is_not_staged() {
    let data = tempfile::tempdir().unwrap();
    let mut net = server("ok-1.2.0");
    let v = check(
        &net,
        BASE,
        &keys(),
        &UpdaterState::default(),
        "1.0.0",
        "linux-x86_64",
    )
    .unwrap()
    .unwrap();
    net.0
        .insert(v.offer.artifact.url.clone(), b"something else".to_vec());
    let mut state = v.state.clone();
    let r = download_and_stage(&net, &v.offer, &keys(), &mut state, data.path());
    assert!(matches!(r, Err(Failure::Rejected(Reject::HashMismatch))));
    assert_eq!(state.staged_version, None);
    assert!(!staged_path(data.path(), Version(1, 2, 0)).exists());
}

#[test]
fn nothing_staged_means_nothing_applied() {
    let data = tempfile::tempdir().unwrap();
    let installed = data.path().join("Rooty.AppImage");
    std::fs::write(&installed, "x").unwrap();
    let mut state = UpdaterState::default();
    assert_eq!(
        apply_staged(&mut state, data.path(), &installed, "1.0.0").unwrap(),
        None
    );
    state.staged_version = Some("1.2.0".into()); // but the file is gone
    assert_eq!(
        apply_staged(&mut state, data.path(), &installed, "1.0.0").unwrap(),
        None
    );
    assert_eq!(state.staged_version, None);
    assert_eq!(std::fs::read_to_string(&installed).unwrap(), "x");
}
