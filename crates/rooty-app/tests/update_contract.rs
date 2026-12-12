//! The update manifest contract (contracts/update-manifest.md; FR-028, FR-028c, FR-028d):
//! signature, version, artifact hash and signature, key rotation with replay protection,
//! revoked keys, the reinstall notice and skipped versions. The signed files in
//! `tests/fixtures/update/` were made once with throw-away keys (see its README).
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use rooty_app::updater::{Keys, Reject, UpdaterState, Version, evaluate, key_id, verify_artifact};

const PLATFORM: &str = "linux-x86_64";

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/update")
}

fn read(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap()
}

fn keys() -> Keys {
    Keys {
        current: read("current.pub"),
        backup: read("backup.pub"),
    }
}

fn run(
    name: &str,
    state: &UpdaterState,
    running: &str,
) -> Result<rooty_app::updater::Verified, Reject> {
    evaluate(
        read(&format!("{name}.json")).as_bytes(),
        &read(&format!("{name}.json.minisig")),
        &keys(),
        state,
        running,
        PLATFORM,
    )
}

#[test]
fn a_manifest_signed_by_the_current_key_is_accepted() {
    let v = run("ok-1.2.0", &UpdaterState::default(), "1.0.0").unwrap();
    assert_eq!(v.offer.version, Version(1, 2, 0));
    assert!(v.offer.artifact.url.ends_with("Rooty-1.2.0.AppImage"));
    assert_eq!(v.state, UpdaterState::default(), "nothing to remember");
}

#[test]
fn a_manifest_signed_by_another_key_or_changed_after_signing_is_discarded() {
    assert_eq!(
        run("same-by-other", &UpdaterState::default(), "1.0.0"),
        Err(Reject::BadSignature)
    );
    let text = read("ok-1.2.0.json").replace("1.2.0", "9.9.9");
    let r = evaluate(
        text.as_bytes(),
        &read("ok-1.2.0.json.minisig"),
        &keys(),
        &UpdaterState::default(),
        "1.0.0",
        PLATFORM,
    );
    assert_eq!(r, Err(Reject::BadSignature));
    let garbage = evaluate(
        b"{}",
        "not a signature",
        &keys(),
        &UpdaterState::default(),
        "1.0.0",
        PLATFORM,
    );
    assert!(matches!(
        garbage,
        Err(Reject::Malformed(_) | Reject::BadSignature)
    ));
}

#[test]
fn only_a_newer_version_is_offered() {
    let s = UpdaterState::default();
    assert_eq!(run("old-0.9.0", &s, "1.0.0"), Err(Reject::NotNewer));
    assert_eq!(run("equal-1.0.0", &s, "1.0.0"), Err(Reject::NotNewer));
    assert!(run("ok-1.2.0", &s, "1.1.9").is_ok());
    assert_eq!(run("ok-1.2.0", &s, "1.2.0"), Err(Reject::NotNewer));
    assert!(Version::parse("1.10.0").unwrap() > Version::parse("1.9.9").unwrap());
    assert_eq!(Version::parse("1.2"), None);
    assert_eq!(Version::parse("1.2.3-beta"), None);
}

#[test]
fn a_release_that_failed_to_start_is_skipped_until_a_newer_one_appears() {
    let state = UpdaterState {
        skipped_versions: vec!["1.2.0".into()],
        ..UpdaterState::default()
    };
    assert_eq!(run("ok-1.2.0", &state, "1.0.0"), Err(Reject::Skipped));
    assert!(
        run("after-rotation-by-old-current", &state, "1.0.0").is_ok(),
        "1.4.0 is newer"
    );
}

#[test]
fn the_download_must_match_its_hash_and_signature() {
    let v = run("ok-1.2.0", &UpdaterState::default(), "1.0.0").unwrap();
    let bytes = std::fs::read(dir().join("artifact.bin")).unwrap();
    assert_eq!(verify_artifact(&bytes, &v.offer, &keys(), &v.state), Ok(()));
    let mut changed = bytes.clone();
    changed[0] ^= 1;
    assert_eq!(
        verify_artifact(&changed, &v.offer, &keys(), &v.state),
        Err(Reject::HashMismatch)
    );
    let wrong = run("wrong-sha", &UpdaterState::default(), "1.0.0").unwrap();
    assert_eq!(
        verify_artifact(&bytes, &wrong.offer, &keys(), &wrong.state),
        Err(Reject::HashMismatch)
    );
    let forged = run(
        "artifact-signed-by-other",
        &UpdaterState::default(),
        "1.0.0",
    )
    .unwrap();
    assert_eq!(
        verify_artifact(&bytes, &forged.offer, &keys(), &forged.state),
        Err(Reject::ArtifactSignature)
    );
}

#[test]
fn a_rotation_signed_by_the_backup_key_replaces_and_revokes_the_current_key() {
    let v = run("rotation-3-by-backup", &UpdaterState::default(), "1.0.0").unwrap();
    assert_eq!(v.state.rotation_sequence, 3);
    assert_eq!(
        v.state.current_key.as_deref(),
        Some(read("newcurrent.pub").as_str())
    );
    assert_eq!(v.state.revoked_keys, [read("current.id")]);
    assert_eq!(key_id(&read("current.pub")).unwrap(), read("current.id"));
    // The artifact of that release is signed by the new key.
    let bytes = std::fs::read(dir().join("artifact.bin")).unwrap();
    assert_eq!(verify_artifact(&bytes, &v.offer, &keys(), &v.state), Ok(()));
}

#[test]
fn after_a_rotation_the_new_key_signs_and_the_old_one_is_refused() {
    let state = run("rotation-3-by-backup", &UpdaterState::default(), "1.0.0")
        .unwrap()
        .state;
    assert!(run("after-rotation-by-newcurrent", &state, "1.0.0").is_ok());
    assert_eq!(
        run("after-rotation-by-old-current", &state, "1.0.0"),
        Err(Reject::BadSignature)
    );
}

#[test]
fn a_rotation_must_have_a_higher_sequence_number() {
    let state = UpdaterState {
        rotation_sequence: 3,
        ..UpdaterState::default()
    };
    assert_eq!(
        run("rotation-3-by-backup", &state, "1.0.0"),
        Err(Reject::RotationReplay)
    );
    assert_eq!(
        run("rotation-2-by-backup", &state, "1.0.0"),
        Err(Reject::RotationReplay)
    );
    let state = UpdaterState {
        rotation_sequence: 2,
        ..UpdaterState::default()
    };
    assert!(run("rotation-3-by-backup", &state, "1.0.0").is_ok());
}

#[test]
fn only_the_backup_key_can_rotate() {
    let s = UpdaterState::default();
    assert_eq!(
        run("rotation-3-by-current", &s, "1.0.0"),
        Err(Reject::RotationNotSignedByBackup)
    );
    assert_eq!(
        run("rotation-3-by-other", &s, "1.0.0"),
        Err(Reject::BadSignature)
    );
}

#[test]
fn a_revoked_key_is_never_accepted_again() {
    let state = UpdaterState {
        revoked_keys: vec![read("current.id")],
        ..UpdaterState::default()
    };
    assert_eq!(run("ok-1.2.0", &state, "1.0.0"), Err(Reject::Revoked));
    let backup_revoked = UpdaterState {
        revoked_keys: vec![read("backup.id")],
        ..UpdaterState::default()
    };
    assert_eq!(
        run("rotation-3-by-backup", &backup_revoked, "1.0.0"),
        Err(Reject::Revoked)
    );
}

#[test]
fn the_reinstall_notice_needs_the_release_key_and_changes_nothing_else() {
    let v = run("notice-by-current", &UpdaterState::default(), "1.0.0").unwrap();
    let n = v.state.reinstall_notice.clone().unwrap();
    assert_eq!(n.message_id, "update-reinstall");
    assert_eq!(n.download_url, "https://example.invalid/download");
    let mut without = v.state.clone();
    without.reinstall_notice = None;
    assert_eq!(without, UpdaterState::default(), "nothing but the notice");
    // Signed by the backup key and not a rotation: not accepted.
    assert_eq!(
        run("notice-by-backup", &UpdaterState::default(), "1.0.0"),
        Err(Reject::BadSignature)
    );
}

#[test]
fn a_manifest_without_a_download_for_this_platform_is_discarded() {
    let r = evaluate(
        read("ok-1.2.0.json").as_bytes(),
        &read("ok-1.2.0.json.minisig"),
        &keys(),
        &UpdaterState::default(),
        "1.0.0",
        "macos-aarch64",
    );
    assert_eq!(r, Err(Reject::NoArtifact));
}

#[test]
fn the_state_file_round_trips() {
    let state = UpdaterState {
        current_key: Some(read("newcurrent.pub")),
        revoked_keys: vec![read("current.id")],
        rotation_sequence: 3,
        staged_version: Some("1.3.0".into()),
        previous_version: Some("1.2.0".into()),
        failed_starts: 1,
        skipped_versions: vec!["1.1.0".into()],
        reinstall_notice: Some(rooty_app::updater::ReinstallNotice {
            message_id: "update-reinstall".into(),
            download_url: "https://example.invalid/d".into(),
        }),
    };
    assert_eq!(UpdaterState::from_table(&state.to_table()), state);
    assert_eq!(
        UpdaterState::from_table(&toml::Table::new()),
        UpdaterState::default()
    );
}
