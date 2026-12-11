//! T076: host-key handling — failure categories, the changed-key report (old and new
//! fingerprints, offending entry, removal command), probe pause and resume, and relaxed
//! policies adding no prompts (FR-016, FR-016a, FR-016b, FR-016c). Accepting an unknown key
//! and appending it with hashing is done by `ssh` itself and covered by the integration test
//! against the sshd fixture (T088).
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use rooty_ssh::command::{Sandbox, SshCommand};
use rooty_ssh::host_keys::{
    Diagnosis, KeyState, diagnose, old_fingerprint_args, parse_changed, parse_fingerprints,
    removal_command,
};

const CHANGED: &str = "\
@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@
@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @
@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@
IT IS POSSIBLE THAT SOMEONE IS DOING SOMETHING NASTY!
Someone could be eavesdropping on you right now (man-in-the-middle attack)!
It is also possible that a host key has just been changed.
The fingerprint for the ED25519 key sent by the remote host is
SHA256:N3wFingerPrint0000000000000000000000000000000.
Please contact your system administrator.
Add correct host key in /home/u/.ssh/known_hosts to get rid of this message.
Offending ED25519 key in /home/u/.ssh/known_hosts:12
  remove with:
  ssh-keygen -f '/home/u/.ssh/known_hosts' -R '[web1.example.com]:2222'
Host key for [web1.example.com]:2222 has changed and you have requested strict checking.
Host key verification failed.
";

#[test]
fn failure_categories() {
    assert!(matches!(diagnose(CHANGED), Diagnosis::HostKeyChanged(_)));
    let batch = "No ED25519 host key is known for db.example.com and you have requested strict checking.\r\nHost key verification failed.\r\n";
    assert_eq!(diagnose(batch), Diagnosis::HostKeyNotTrusted);
    assert_eq!(
        diagnose("Host key verification failed.\n"),
        Diagnosis::HostKeyNotTrusted,
        "declined at the prompt"
    );
    assert_eq!(
        diagnose("deploy@web1: Permission denied (publickey,password).\n"),
        Diagnosis::AuthRejected
    );
    for unreachable in [
        "ssh: Could not resolve hostname nope.invalid: Name or service not known",
        "ssh: connect to host 10.0.0.9 port 22: Connection refused",
        "ssh: connect to host 10.0.0.9 port 22: Connection timed out",
        "kex_exchange_identification: Connection closed by remote host\r\nConnection closed by UNKNOWN port 65535",
        "channel 0: open failed: connect failed: No route to host\r\nstdio forwarding failed",
    ] {
        assert_eq!(
            diagnose(unreachable),
            Diagnosis::Unreachable,
            "{unreachable}"
        );
    }
    assert_eq!(
        diagnose("\nBad owner or permissions on /home/u/.ssh/config\n"),
        Diagnosis::Other("Bad owner or permissions on /home/u/.ssh/config".into())
    );
}

#[test]
fn the_changed_key_report_is_parsed() {
    let c = parse_changed(CHANGED);
    assert_eq!(c.key_type.as_deref(), Some("ED25519"));
    assert_eq!(
        c.new_fingerprint.as_deref(),
        Some("SHA256:N3wFingerPrint0000000000000000000000000000000")
    );
    assert_eq!(
        c.offending,
        Some((PathBuf::from("/home/u/.ssh/known_hosts"), 12))
    );
    assert_eq!(
        removal_command(&c, "web1.example.com", 2222),
        "ssh-keygen -f '/home/u/.ssh/known_hosts' -R '[web1.example.com]:2222'"
    );
    let windows = "Offending ECDSA key in C:\\Users\\u/.ssh/known_hosts:3\r\nREMOTE HOST IDENTIFICATION HAS CHANGED";
    assert_eq!(
        parse_changed(windows).offending,
        Some((PathBuf::from("C:\\Users\\u/.ssh/known_hosts"), 3))
    );
}

#[cfg(unix)]
#[test]
fn removal_command_is_built_when_ssh_printed_none() {
    use rooty_ssh::host_keys::{ChangedKey, known_hosts_name};
    let c = ChangedKey {
        offending: Some((PathBuf::from("/h/known hosts"), 2)),
        ..ChangedKey::default()
    };
    assert_eq!(
        removal_command(&c, "a.example", 22),
        "ssh-keygen -f '/h/known hosts' -R 'a.example'"
    );
    assert_eq!(
        removal_command(&ChangedKey::default(), "it's", 2200),
        r"ssh-keygen -R '[it'\''s]:2200'"
    );
    assert_eq!(known_hosts_name("a", 22), "a");
}

#[test]
fn old_fingerprints_from_ssh_keygen() {
    let out = "# Host example.com found: line 1 \nexample.com ED25519 SHA256:YDrHyyY22RAcV+/2V5OL6g4dwx1sS0Td18GdGKypuXI\n";
    assert_eq!(
        parse_fingerprints(out),
        [(
            "ED25519".into(),
            "SHA256:YDrHyyY22RAcV+/2V5OL6g4dwx1sS0Td18GdGKypuXI".into()
        )]
    );
    assert_eq!(parse_fingerprints(""), []);
}

#[test]
fn old_fingerprint_lookup_with_real_ssh_keygen() {
    let dir = tempfile::tempdir().unwrap();
    let key = dir.path().join("k");
    let Ok(status) = std::process::Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&key)
        .stdout(std::process::Stdio::null())
        .status()
    else {
        eprintln!("ssh-keygen not installed; skipped");
        return;
    };
    assert!(status.success());
    let public = std::fs::read_to_string(key.with_extension("pub")).unwrap();
    let blob: Vec<&str> = public.split_whitespace().take(2).collect();
    let kh = dir.path().join("known_hosts");
    std::fs::write(&kh, format!("[web.example]:2222 {}\n", blob.join(" "))).unwrap();
    // Hashed entries are found too.
    std::process::Command::new("ssh-keygen")
        .arg("-H")
        .arg("-f")
        .arg(&kh)
        .output()
        .unwrap();
    let out = std::process::Command::new("ssh-keygen")
        .args(old_fingerprint_args("web.example", 2222, &kh))
        .output()
        .unwrap();
    let fps = parse_fingerprints(&String::from_utf8_lossy(&out.stdout));
    assert_eq!(fps.len(), 1);
    assert_eq!(fps[0].0, "ED25519");
    assert!(fps[0].1.starts_with("SHA256:"));
}

#[test]
fn probes_pause_on_a_changed_key_until_checked_again() {
    let mut s = KeyState::default();
    assert_eq!(s.marker_id(), None);
    s.update(Some(&Diagnosis::HostKeyNotTrusted));
    assert_eq!(
        (s.marker_id(), s.probes_paused()),
        (Some("host-key-not-trusted"), false)
    );
    s.update(Some(&diagnose(CHANGED)));
    assert_eq!(
        (s.marker_id(), s.probes_paused()),
        (Some("host-key-changed"), true)
    );
    s.update(Some(&Diagnosis::Unreachable));
    assert!(s.probes_paused(), "other failures change nothing");
    s.check_again();
    assert_eq!(s, KeyState::Trusted);
    s.update(Some(&Diagnosis::HostKeyNotTrusted));
    s.update(None);
    assert_eq!(s, KeyState::Trusted, "accepted at the next connection");
}

#[test]
fn relaxed_hosts_get_no_extra_checks() {
    // Rooty adds no StrictHostKeyChecking for hosts whose config relaxes it, so ssh decides.
    let (_, args) = SshCommand::new(Sandbox::None).probe("lab", true).argv();
    assert!(
        !args
            .iter()
            .any(|a| a.to_string_lossy().contains("StrictHostKeyChecking"))
    );
    let (_, args) = SshCommand::new(Sandbox::None)
        .session("lab", Some(30))
        .argv();
    assert!(
        !args
            .iter()
            .any(|a| a.to_string_lossy().contains("StrictHostKeyChecking"))
    );
}

#[test]
fn the_failing_hop_is_named() {
    use rooty_ssh::host_keys::{FailedHop, failed_hop};
    assert_eq!(
        failed_hop(
            "ssh: connect to host 127.0.0.1 port 2299: Connection refused\r\nConnection closed by UNKNOWN port 65535\r\n"
        ),
        Some(FailedHop::Connect {
            host: "127.0.0.1".into(),
            port: 2299,
            reason: "Connection refused".into()
        })
    );
    assert_eq!(
        failed_hop(
            "channel 0: open failed: connect failed: Name does not resolve\nstdio forwarding failed\n"
        ),
        Some(FailedHop::Forward {
            reason: "connect failed: Name does not resolve".into()
        })
    );
    assert_eq!(
        failed_hop("ssh: Could not resolve hostname nowhere.invalid: Name or service not known\n"),
        Some(FailedHop::Resolve {
            host: "nowhere.invalid".into()
        })
    );
    assert_eq!(
        failed_hop("rooty@127.0.0.1: Permission denied (password).\n"),
        None
    );
}
