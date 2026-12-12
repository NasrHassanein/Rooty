//! T118: the probe command's output parsing, size limits, exit/stderr → state mapping
//! (including a failing jump hop) and relaxed host-key handling (contracts/metrics-probe.md;
//! FR-019, FR-021, FR-016c).
#![allow(clippy::unwrap_used)]

use rooty_metrics::parse::parse;
use rooty_metrics::probe::{Outcome, Raw, SCRIPT, classify, relaxed};
use rooty_metrics::registry::{MetricKind, REGISTRY};
use rooty_metrics::state::ProbeState;
use rooty_ssh::host_keys::FailedHop;
use rooty_sshconfig::HostKeyPolicy;

const GOOD: &str = "rooty_probe=1\nos=Linux\ncpu_pct=12.5\nmem_pct=63.0\ndisk_root_pct=41\nload_1m=0.42\nuptime_secs=864000\n";

fn ok(stdout: &str) -> Raw {
    Raw {
        exit: Some(0),
        stdout: stdout.as_bytes().to_vec(),
        ..Raw::default()
    }
}

fn failed(exit: i32, stderr: &str) -> Raw {
    Raw {
        exit: Some(exit),
        stderr: stderr.as_bytes().to_vec(),
        ..Raw::default()
    }
}

fn failure(raw: &Raw) -> rooty_metrics::probe::Failure {
    match classify(raw) {
        Outcome::Failure(f) => f,
        Outcome::Success(v) => panic!("expected a failure, got {v:?}"),
    }
}

#[test]
fn the_registry_is_the_fixed_v1_set_in_display_order() {
    let ids: Vec<_> = REGISTRY.iter().map(|k| k.id()).collect();
    assert_eq!(
        ids,
        [
            "cpu_pct",
            "mem_pct",
            "disk_root_pct",
            "load_1m",
            "uptime_secs"
        ]
    );
    let thresholds: Vec<_> = REGISTRY.iter().map(|k| k.threshold_applies()).collect();
    assert_eq!(thresholds, [true, true, true, false, false]);
}

#[test]
fn a_full_output_gives_every_metric() {
    let p = parse(GOOD).unwrap();
    assert_eq!(p.os.as_deref(), Some("Linux"));
    assert!(!p.unsupported);
    assert_eq!(p.values[&MetricKind::Cpu], 12.5);
    assert_eq!(p.values[&MetricKind::Memory], 63.0);
    assert_eq!(p.values[&MetricKind::Disk], 41.0);
    assert_eq!(p.values[&MetricKind::Load], 0.42);
    assert_eq!(p.values[&MetricKind::Uptime], 864_000.0);
}

#[test]
fn unknown_keys_are_ignored_and_a_bad_metric_only_drops_itself() {
    let p = parse(&format!(
        "{GOOD}future_metric=7\nmem_pct=banana\ndisk_root_pct=150\n"
    ))
    .unwrap();
    assert_eq!(
        p.values.len(),
        5,
        "the first occurrence of a key wins, unknown keys are ignored"
    );

    let p = parse("rooty_probe=1\nos=Linux\ncpu_pct=250\nmem_pct=x\ndisk_root_pct=4.5\nload_1m=-1\nuptime_secs=12\n")
        .unwrap();
    assert_eq!(
        p.values.keys().copied().collect::<Vec<_>>(),
        [MetricKind::Uptime],
        "out-of-range, malformed, non-integer and negative values are absent"
    );
}

#[test]
fn output_without_the_version_line_is_not_a_probe() {
    assert_eq!(parse("cpu_pct=1\n"), None);
    assert_eq!(parse("rooty_probe=2\ncpu_pct=1\n"), None);
    assert_eq!(parse(""), None);
}

#[test]
fn a_host_that_is_not_linux_has_no_metrics() {
    let p = parse("rooty_probe=1\nos=Darwin\nunsupported=1\ncpu_pct=5\n").unwrap();
    assert!(p.unsupported);
    assert_eq!(p.values.len(), 0);
}

#[test]
fn exit_zero_with_good_output_is_a_success() {
    let Outcome::Success(values) = classify(&ok(GOOD)) else {
        panic!("expected success")
    };
    assert_eq!(values.len(), 5);
}

#[test]
fn unsupported_or_invalid_output_is_unavailable() {
    let f = failure(&ok("rooty_probe=1\nos=FreeBSD\nunsupported=1\n"));
    assert_eq!(f.state, ProbeState::Unavailable);
    assert!(f.reason.contains("FreeBSD"));
    assert_eq!(failure(&ok("hello\n")).state, ProbeState::Unavailable);
    assert_eq!(failure(&ok("")).state, ProbeState::Unavailable);
}

#[test]
fn a_failing_remote_shell_is_unavailable() {
    let f = failure(&failed(127, "sh: awk: not found\n"));
    assert_eq!(
        (f.state, f.reason.as_str()),
        (ProbeState::Unavailable, "sh: awk: not found")
    );
}

#[test]
fn ssh_failures_map_to_their_states() {
    let cases = [
        (
            "user@host: Permission denied (publickey,password).\n",
            ProbeState::AuthRequired,
        ),
        (
            "Host key verification failed.\n",
            ProbeState::HostKeyUntrusted,
        ),
        (
            "ssh: connect to host 10.0.0.9 port 22: Connection refused\n",
            ProbeState::Unreachable,
        ),
        ("ssh: something odd happened\n", ProbeState::Unreachable),
    ];
    for (stderr, state) in cases {
        assert_eq!(failure(&failed(255, stderr)).state, state, "{stderr}");
    }
}

#[test]
fn a_changed_key_is_reported_even_though_the_text_also_says_verification_failed() {
    let stderr = "@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@\n\
        @    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\n\
        @@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@@\n\
        Host key verification failed.\n";
    assert_eq!(
        failure(&failed(255, stderr)).state,
        ProbeState::HostKeyChanged
    );
}

#[test]
fn the_last_stderr_line_is_kept_as_the_reason() {
    let f = failure(&failed(
        255,
        "Warning: something\nssh: connect to host h port 22: No route to host\n\n",
    ));
    assert_eq!(f.reason, "ssh: connect to host h port 22: No route to host");
}

#[test]
fn a_failing_jump_hop_is_named() {
    let f = failure(&failed(
        255,
        "ssh: connect to host 127.0.0.1 port 2299: Connection refused\n\
         kex_exchange_identification: Connection closed by remote host\n",
    ));
    assert_eq!(f.state, ProbeState::Unreachable);
    assert_eq!(
        f.hop,
        Some(FailedHop::Connect {
            host: "127.0.0.1".into(),
            port: 2299,
            reason: "Connection refused".into()
        })
    );
    let f = failure(&failed(
        255,
        "channel 0: open failed: connect failed: Name does not resolve\nstdio forwarding failed\n",
    ));
    assert!(matches!(f.hop, Some(FailedHop::Forward { .. })));
}

#[test]
fn a_timeout_or_a_kill_is_unreachable() {
    let timed = Raw {
        timed_out: true,
        ..Raw::default()
    };
    assert_eq!(failure(&timed).state, ProbeState::Unreachable);
    let killed = Raw {
        exit: None,
        ..Raw::default()
    };
    assert_eq!(failure(&killed).state, ProbeState::Unreachable);
}

#[test]
fn only_the_strict_policy_refuses_unknown_keys() {
    assert!(!relaxed(HostKeyPolicy::Strict));
    assert!(relaxed(HostKeyPolicy::AcceptNew));
    assert!(relaxed(HostKeyPolicy::Off));
    // A changed key is never accepted, whatever the policy: classification does not depend
    // on it.
    let stderr = "WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!\n";
    assert_eq!(
        failure(&failed(255, stderr)).state,
        ProbeState::HostKeyChanged
    );
}

#[test]
fn the_script_only_reads() {
    for banned in [
        ">>", "> /", ">/", "> $", "rm ", "mktemp", "tee ", "touch ", "mkdir", "install", "curl",
        "wget", "sudo",
    ] {
        assert!(
            !SCRIPT.contains(banned),
            "the probe must stay read-only: {banned:?}"
        );
    }
    for needed in [
        "rooty_probe=1",
        "unsupported=1",
        "/proc/stat",
        "/proc/meminfo",
        "/proc/loadavg",
        "/proc/uptime",
        "df -P /",
    ] {
        assert!(SCRIPT.contains(needed), "{needed}");
    }
}

#[cfg(unix)]
mod runner {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;
    use std::time::{Duration, Instant};

    use rooty_metrics::probe::{self, MAX_OUTPUT, Outcome, SCRIPT, classify};
    use rooty_metrics::registry::MetricKind;
    use rooty_metrics::state::ProbeState;
    use rooty_ssh::command::{Sandbox, SshCommand};

    /// An "ssh" that ignores its arguments and runs `body`.
    fn fake_ssh(dir: &Path, body: &str) -> SshCommand {
        let path = dir.join("fake-ssh");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        SshCommand::new(Sandbox::None)
            .program(&path)
            .probe("anyhost", false)
    }

    #[test]
    fn the_real_script_runs_locally() {
        let dir = tempfile::tempdir().unwrap();
        // The fake ssh runs the script it receives on stdin, like the remote shell would.
        let cmd = fake_ssh(dir.path(), "exec sh -s");
        let raw = probe::run(&cmd, SCRIPT, Duration::from_secs(20)).unwrap();
        assert_eq!(
            raw.exit,
            Some(0),
            "{}",
            String::from_utf8_lossy(&raw.stderr)
        );
        let out = classify(&raw);
        if cfg!(target_os = "linux") {
            let Outcome::Success(values) = out else {
                panic!("{out:?}\n{}", String::from_utf8_lossy(&raw.stdout))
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
        } else {
            let Outcome::Failure(f) = out else {
                panic!("a host that is not Linux has no metrics")
            };
            assert_eq!(f.state, ProbeState::Unavailable);
        }
    }

    #[test]
    fn the_script_reads_stdin_and_never_touches_the_directory_it_runs_in() {
        let dir = tempfile::tempdir().unwrap();
        let cmd = fake_ssh(dir.path(), "cd \"$(dirname \"$0\")\" && exec sh -s");
        let before = std::fs::read_dir(dir.path()).unwrap().count();
        let _ = probe::run(&cmd, SCRIPT, Duration::from_secs(20)).unwrap();
        let after = std::fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(after, before, "no files written (FR-021)");
    }

    #[test]
    fn output_beyond_the_limit_is_dropped_without_blocking_the_child() {
        let dir = tempfile::tempdir().unwrap();
        // 1 MiB on each stream, then a clean exit: the child must not block on a full pipe.
        let cmd = fake_ssh(
            dir.path(),
            "echo rooty_probe=1; yes xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx | head -c 1048576; \
             yes e | head -c 1048576 >&2; exit 0",
        );
        let raw = probe::run(&cmd, SCRIPT, Duration::from_secs(20)).unwrap();
        assert_eq!(raw.exit, Some(0));
        assert_eq!(raw.stdout.len(), MAX_OUTPUT);
        assert_eq!(raw.stderr.len(), MAX_OUTPUT);
        assert!(!raw.timed_out);
    }

    #[test]
    fn a_probe_that_hangs_is_killed_at_the_deadline() {
        let dir = tempfile::tempdir().unwrap();
        let cmd = fake_ssh(dir.path(), "exec sleep 60");
        let start = Instant::now();
        let raw = probe::run(&cmd, SCRIPT, Duration::from_millis(300)).unwrap();
        assert!(raw.timed_out);
        assert!(start.elapsed() < Duration::from_secs(10));
        let Outcome::Failure(f) = classify(&raw) else {
            panic!("expected a failure")
        };
        assert_eq!(f.state, ProbeState::Unreachable);
    }

    #[test]
    fn exit_codes_and_stderr_come_through() {
        let dir = tempfile::tempdir().unwrap();
        let cmd = fake_ssh(
            dir.path(),
            "echo 'user@h: Permission denied (publickey).' >&2; exit 255",
        );
        let raw = probe::run(&cmd, SCRIPT, Duration::from_secs(10)).unwrap();
        assert_eq!(raw.exit, Some(255));
        let Outcome::Failure(f) = classify(&raw) else {
            panic!("expected a failure")
        };
        assert_eq!(f.state, ProbeState::AuthRequired);
    }

    #[test]
    fn a_missing_ssh_is_an_error_not_a_state() {
        let cmd = SshCommand::new(Sandbox::None)
            .program("/nonexistent/ssh")
            .probe("h", false);
        assert!(probe::run(&cmd, SCRIPT, Duration::from_secs(1)).is_err());
    }
}
