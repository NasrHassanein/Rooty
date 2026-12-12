//! T125: metric probes against the OpenSSH container fixture — real values from a Linux host,
//! the Unreachable state when the container stops and recovery when it starts again, a
//! password-only host (probes never prompt, so `AuthRequired`), an unknown host key, a jump
//! host that is down, and a changed key (FR-021, FR-023, FR-016a–c; SC-005).
//!
//! Start the fixture first: `tests/fixtures/sshd/up.sh`; run with
//! `cargo test -p rooty-metrics --test metrics -- --ignored --test-threads=1`. Linux/macOS
//! only (the fixture needs containers). The test that stops a container uses its own copy.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use rooty_metrics::probe::{self, Failure, Outcome, SCRIPT, TIMEOUT};
use rooty_metrics::registry::MetricKind;
use rooty_metrics::state::{ProbeState, Snapshot, Stamp};
use rooty_settings::settings::Thresholds;
use rooty_ssh::command::{Sandbox, SshCommand};
use rooty_ssh::host_keys::FailedHop;
use rooty_sshconfig::HostKeyPolicy;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/sshd")
}

/// The fixture config plus hosts for the failure cases.
fn config(dir: &Path) -> PathBuf {
    let fx = fixture().canonicalize().unwrap();
    let keys = fx.join("keys");
    assert!(
        fx.join("config").exists(),
        "start the fixture first: tests/fixtures/sshd/up.sh"
    );
    let common = format!(
        "    User rooty\n    IdentityFile {k}/client_ed25519\n    IdentitiesOnly yes\n    UserKnownHostsFile {k}/known_hosts\n    StrictHostKeyChecking yes\n    ConnectTimeout 5\n",
        k = keys.display()
    );
    let text = format!(
        "Include {cfg}\n\
         Host dead\n    HostName 127.0.0.1\n    Port 2299\n\
         Host behind-dead-jump\n    HostName 127.0.0.1\n    Port 2201\n    ProxyJump dead\n\
         Host changed-key\n    HostName 127.0.0.1\n    Port 2202\n    HostKeyAlias target\n\
         Host victim\n    HostName 127.0.0.1\n    Port 2204\n    HostKeyAlias target\n\
         Host relaxed-off\n    HostName 127.0.0.1\n    Port 2201\n    HostKeyAlias rooty-metrics-relaxed\n    StrictHostKeyChecking no\n    UserKnownHostsFile {own}\n    User rooty\n    IdentityFile {k}/client_ed25519\n    IdentitiesOnly yes\n\
         Host dead behind-dead-jump changed-key victim\n{common}",
        cfg = fx.join("config").display(),
        k = keys.display(),
        own = dir.join("known_hosts").display(),
    );
    let path = dir.join("config");
    std::fs::write(&path, text).unwrap();
    path
}

fn probe(config: &Path, alias: &str, policy: HostKeyPolicy) -> Outcome {
    let cmd = SshCommand::new(Sandbox::None)
        .config_file(config)
        .probe(alias, probe::relaxed(policy));
    let raw = probe::run(&cmd, SCRIPT, TIMEOUT).unwrap();
    probe::classify(&raw)
}

fn failure(o: Outcome) -> Failure {
    match o {
        Outcome::Failure(f) => f,
        Outcome::Success(v) => panic!("expected a failure, got {v:?}"),
    }
}

fn engine() -> String {
    ["podman", "docker"]
        .into_iter()
        .find(|e| Command::new(e).arg("--version").output().is_ok())
        .unwrap()
        .to_owned()
}

fn container(action: &str, name: &str) {
    let out = Command::new(engine())
        .args([action, name])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{action} {name}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A throw-away copy of the target on its own port, so that stopping it cannot disturb other
/// tests running against the shared fixture in parallel. Removed when dropped.
struct Victim;

impl Victim {
    const NAME: &'static str = "rooty-metrics-victim";

    fn start() -> Self {
        let keys = fixture().canonicalize().unwrap().join("keys");
        let _ = Command::new(engine())
            .args(["rm", "-f", Self::NAME])
            .output();
        let out = Command::new(engine())
            .args([
                "run",
                "-d",
                "--name",
                Self::NAME,
                "-p",
                "127.0.0.1:2204:22",
                "-e",
                "ROLE=target",
                "-v",
            ])
            .arg(format!("{}:/fixture:ro,Z", keys.display()))
            .arg("localhost/rooty-sshd-fixture:1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Self
    }
}

impl Drop for Victim {
    fn drop(&mut self) {
        let _ = Command::new(engine())
            .args(["rm", "-f", Self::NAME])
            .output();
    }
}

fn wait_until_up(config: &Path, alias: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if matches!(
            probe(config, alias, HostKeyPolicy::Strict),
            Outcome::Success(_)
        ) {
            return;
        }
        assert!(Instant::now() < deadline, "{alias} did not come back");
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[test]
#[ignore = "needs the OpenSSH fixture (tests/fixtures/sshd/up.sh)"]
fn a_linux_host_gives_every_metric() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let Outcome::Success(values) = probe(&cfg, "target", HostKeyPolicy::Strict) else {
        panic!("the target should answer")
    };
    for kind in [
        MetricKind::Cpu,
        MetricKind::Memory,
        MetricKind::Disk,
        MetricKind::Load,
        MetricKind::Uptime,
    ] {
        assert!(values.contains_key(&kind), "{kind:?} missing: {values:?}");
    }
    assert!((0.0..=100.0).contains(&values[&MetricKind::Cpu]));
    assert!(values[&MetricKind::Uptime] >= 0.0);
}

#[test]
#[ignore = "needs the OpenSSH fixture (tests/fixtures/sshd/up.sh)"]
fn the_probe_writes_nothing_on_the_host() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let listing = |path: &str| {
        let out = Command::new(engine())
            .args([
                "exec",
                "rooty-target",
                "sh",
                "-c",
                &format!("find {path} -type f -printf '%p %s %T@\\n' | sort | md5sum"),
            ])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    // The first login of a fresh container creates its own files; only later ones count.
    let _ = probe(&cfg, "target", HostKeyPolicy::Strict);
    let before = (listing("/tmp"), listing("/home/rooty"), listing("/var/tmp"));
    assert!(matches!(
        probe(&cfg, "target", HostKeyPolicy::Strict),
        Outcome::Success(_)
    ));
    let after = (listing("/tmp"), listing("/home/rooty"), listing("/var/tmp"));
    assert_eq!(before, after, "read-only (FR-021)");
}

#[test]
#[ignore = "needs the OpenSSH fixture (tests/fixtures/sshd/up.sh)"]
fn stopping_the_container_makes_the_host_unreachable_then_stale_and_it_recovers() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let t = Thresholds::default();
    let mut snap = Snapshot::disabled();
    snap.enable();
    let started = Instant::now();
    let stamp = |at: Instant| Stamp {
        mono: at.duration_since(started),
        wall: std::time::SystemTime::now(),
    };

    let _victim = Victim::start();
    wait_until_up(&cfg, "victim");
    let first = probe(&cfg, "victim", HostKeyPolicy::Strict);
    snap.record(&first, stamp(Instant::now()), &t);
    assert_eq!(snap.state, ProbeState::Ok);

    container("stop", Victim::NAME);
    let f = failure(probe(&cfg, "victim", HostKeyPolicy::Strict));
    assert_eq!(f.state, ProbeState::Unreachable, "{f:?}");
    snap.record(&Outcome::Failure(f), stamp(Instant::now()), &t);
    assert_eq!(snap.state, ProbeState::Unreachable);
    assert!(
        snap.values_are_stale(),
        "the last values stay, marked stale"
    );

    container("start", Victim::NAME);
    wait_until_up(&cfg, "victim");
    snap.record(
        &probe(&cfg, "victim", HostKeyPolicy::Strict),
        stamp(Instant::now()),
        &t,
    );
    assert_eq!(snap.state, ProbeState::Ok);
    // Quiet for longer than twice the interval: stale.
    snap.tick(
        Instant::now().duration_since(started) + Duration::from_secs(25),
        Duration::from_secs(10),
    );
    assert_eq!(snap.state, ProbeState::Stale);
}

#[test]
#[ignore = "needs the OpenSSH fixture (tests/fixtures/sshd/up.sh)"]
fn a_password_only_host_needs_authentication_and_never_prompts() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let start = Instant::now();
    let f = failure(probe(&cfg, "pwonly", HostKeyPolicy::Strict));
    assert_eq!(f.state, ProbeState::AuthRequired, "{f:?}");
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "BatchMode fails at once instead of waiting for a password"
    );
}

#[test]
#[ignore = "needs the OpenSSH fixture (tests/fixtures/sshd/up.sh)"]
fn an_unknown_key_is_not_trusted_unless_the_host_relaxes_checking() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let f = failure(probe(&cfg, "unknown-key", HostKeyPolicy::Strict));
    assert_eq!(f.state, ProbeState::HostKeyUntrusted, "{f:?}");
    // The host's own config says `StrictHostKeyChecking no`: the probe behaves like ssh.
    assert!(
        matches!(
            probe(&cfg, "relaxed-off", HostKeyPolicy::Off),
            Outcome::Success(_)
        ),
        "FR-016c"
    );
}

#[test]
#[ignore = "needs the OpenSSH fixture (tests/fixtures/sshd/up.sh)"]
fn a_changed_key_is_reported_and_pauses_probes() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let f = failure(probe(&cfg, "changed-key", HostKeyPolicy::Strict));
    assert_eq!(f.state, ProbeState::HostKeyChanged, "{f:?}");
    let mut snap = Snapshot::disabled();
    snap.enable();
    snap.record(
        &Outcome::Failure(f),
        Stamp {
            mono: Duration::ZERO,
            wall: std::time::SystemTime::now(),
        },
        &Thresholds::default(),
    );
    assert!(snap.probes_paused());
}

#[test]
#[ignore = "needs the OpenSSH fixture (tests/fixtures/sshd/up.sh)"]
fn a_dead_jump_host_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let f = failure(probe(&cfg, "behind-dead-jump", HostKeyPolicy::Strict));
    assert_eq!(f.state, ProbeState::Unreachable, "{f:?}");
    match f.hop {
        Some(FailedHop::Connect { port, .. }) => {
            assert_eq!(port, 2299, "the jump host, not the target");
        }
        other => panic!("the failing hop should be named: {other:?}"),
    }
}

#[test]
#[ignore = "needs the OpenSSH fixture (tests/fixtures/sshd/up.sh)"]
fn a_host_through_a_live_jump_host_works() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    assert!(matches!(
        probe(&cfg, "via-jump", HostKeyPolicy::Strict),
        Outcome::Success(_)
    ));
}
