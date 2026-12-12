//! T074: ssh discovery and version check, the command builder for sessions, probes and
//! `ssh -G`, keep-alive injection only when the host sets none, and the Flatpak prefix
//! (FR-015, FR-015a, FR-017j; research R1, R23, R29).
#![allow(clippy::unwrap_used)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use rooty_ssh::command::{Sandbox, SshCommand, needs_keepalive};
use rooty_ssh::discover::{Discovery, classify, discover, find_on_path, parse_version};

fn strs(v: &[OsString]) -> Vec<String> {
    v.iter().map(|s| s.to_string_lossy().into_owned()).collect()
}

fn args(c: &SshCommand) -> Vec<String> {
    strs(&c.argv().1)
}

#[test]
fn print_config_with_a_chosen_file() {
    let (prog, a) = SshCommand::new(Sandbox::None)
        .config_file(Path::new("/x/my config"))
        .print_config("web1")
        .argv();
    assert_eq!(prog, "ssh");
    assert_eq!(strs(&a), ["-F", "/x/my config", "-G", "--", "web1"]);
}

#[test]
fn the_default_config_is_not_passed_with_f() {
    let default = Path::new("/h/.ssh/config");
    let c = SshCommand::new(Sandbox::None)
        .config_choice(default, default)
        .print_config("a");
    assert_eq!(
        args(&c),
        ["-G", "--", "a"],
        "-F would skip the system-wide config"
    );
    let c = SshCommand::new(Sandbox::None)
        .config_choice(Path::new("/other"), default)
        .print_config("a");
    assert_eq!(args(&c)[..2], ["-F", "/other"]);
}

#[test]
fn sessions_add_keepalives_only_when_the_host_sets_none() {
    assert!(needs_keepalive(None));
    assert!(needs_keepalive(Some(0)));
    assert!(!needs_keepalive(Some(60)));
    let c = SshCommand::new(Sandbox::None).session("web", None);
    assert_eq!(
        args(&c),
        [
            "-o",
            "ServerAliveInterval=3",
            "-o",
            "ServerAliveCountMax=3",
            "--",
            "web"
        ]
    );
    let c = SshCommand::new(Sandbox::None).session("web", Some(60));
    assert_eq!(
        args(&c),
        ["--", "web"],
        "the user's values are never overridden"
    );
}

#[test]
fn probes_never_prompt_and_refuse_unknown_keys_unless_relaxed() {
    let c = SshCommand::new(Sandbox::None).probe("db", false);
    assert_eq!(
        args(&c),
        [
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "ConnectTimeout=10",
            "--",
            "db",
            "sh",
            "-s"
        ]
    );
    let c = SshCommand::new(Sandbox::None).probe("lab", true);
    assert_eq!(
        args(&c),
        [
            "-T",
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=10",
            "--",
            "lab",
            "sh",
            "-s"
        ]
    );
}

#[test]
fn probes_unset_the_askpass_variables_in_both_sandbox_modes() {
    let direct = SshCommand::new(Sandbox::None)
        .probe("db", false)
        .to_command();
    let removed: Vec<_> = direct
        .get_envs()
        .filter(|(_, v)| v.is_none())
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    assert_eq!(removed, ["SSH_ASKPASS", "SSH_ASKPASS_REQUIRE"]);

    let (prog, a) = SshCommand::new(Sandbox::Flatpak).probe("db", false).argv();
    assert_eq!(prog, "flatpak-spawn");
    assert_eq!(
        strs(&a)[..7],
        [
            "--host",
            "env",
            "-u",
            "SSH_ASKPASS",
            "-u",
            "SSH_ASKPASS_REQUIRE",
            "ssh"
        ]
    );
}

#[test]
fn flatpak_runs_the_host_ssh_and_forwards_the_environment() {
    let c = SshCommand::new(Sandbox::Flatpak)
        .env("SSH_ASKPASS_REQUIRE", "force")
        .print_config("a");
    let (prog, a) = c.argv();
    assert_eq!(prog, "flatpak-spawn");
    assert_eq!(
        strs(&a),
        [
            "--host",
            "--env=SSH_ASKPASS_REQUIRE=force",
            "ssh",
            "-G",
            "--",
            "a"
        ]
    );
    assert_eq!(c.envs().len(), 1);
}

#[test]
fn version_parsing() {
    assert_eq!(
        parse_version("OpenSSH_9.6p1 Ubuntu-3ubuntu13, OpenSSL 3.0.13 30 Jan 2024"),
        Some((9, 6))
    );
    assert_eq!(
        parse_version("OpenSSH_for_Windows_8.6p1, LibreSSL 3.4.3"),
        Some((8, 6))
    );
    assert_eq!(parse_version("OpenSSH_10.0p2, OpenSSL 3.5"), Some((10, 0)));
    assert_eq!(parse_version("Sun_SSH_1.1"), None);
    let p = PathBuf::from("/usr/bin/ssh");
    assert!(
        classify(p.clone(), "OpenSSH_8.4p1, OpenSSL").is_ready(),
        "8.4 is the minimum"
    );
    assert_eq!(
        classify(p.clone(), "OpenSSH_8.3p1"),
        Discovery::TooOld {
            program: p.clone(),
            version: (8, 3)
        }
    );
    let d = classify(p, "\nsomething else\n");
    assert_eq!(d.banner_id(), Some("ssh-unrecognized"));
    assert_eq!(Discovery::NotFound.banner_id(), Some("ssh-missing"));
}

#[test]
fn missing_custom_path_is_not_found() {
    assert_eq!(
        discover(Some(Path::new("/no/such/ssh")), &Sandbox::None),
        Discovery::NotFound
    );
    assert_eq!(find_on_path("ssh", std::ffi::OsStr::new("")), None);
}

#[cfg(unix)]
#[test]
fn discovery_runs_the_version_check() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, version: &str| {
        let p = dir.path().join(name);
        std::fs::write(&p, format!("#!/bin/sh\necho '{version}, OpenSSL 3' >&2\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    };
    let new = write("ssh", "OpenSSH_9.9p1");
    let old = write("old-ssh", "OpenSSH_7.4p1");
    assert_eq!(
        find_on_path("ssh", dir.path().as_os_str()),
        Some(new.clone())
    );
    assert_eq!(
        discover(Some(&new), &Sandbox::None),
        Discovery::Ready {
            program: new,
            version: (9, 9)
        }
    );
    assert_eq!(
        discover(Some(&old), &Sandbox::None),
        Discovery::TooOld {
            program: old,
            version: (7, 4)
        }
    );
}

#[test]
fn flatpak_sessions_run_inside_the_resize_wrapper() {
    let c = SshCommand::new(Sandbox::Flatpak)
        .forward_resize()
        .session("web", Some(5));
    assert!(c.resize_signal());
    let (prog, a) = c.argv();
    assert_eq!(prog, "flatpak-spawn");
    let a = strs(&a);
    assert_eq!(a[..3], ["--host", "sh", "-c"]);
    assert_eq!(a[4..], ["rooty-ssh", "ssh", "--", "web"]);
    assert!(
        !SshCommand::new(Sandbox::None)
            .forward_resize()
            .resize_signal(),
        "only needed in Flatpak"
    );
}

#[cfg(unix)]
#[test]
fn the_resize_wrapper_runs_the_program_and_keeps_its_exit_code() {
    use rooty_ssh::command::FLATPAK_RESIZE_WRAPPER;
    let out = std::process::Command::new("sh")
        .args([
            "-c",
            FLATPAK_RESIZE_WRAPPER,
            "rooty-ssh",
            "sh",
            "-c",
            "echo \"$1\"; exit 7",
            "x",
            "hello world",
        ])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello world\n");
    assert_eq!(out.status.code(), Some(7));
}
