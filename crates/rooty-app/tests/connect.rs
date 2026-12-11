//! The session command for a host: keep-alives only when the host sets none (FR-017j), `-F`
//! only for a non-default config, askpass env for interactive sessions (FR-017f), and the
//! resize wrapper in the Flatpak (ADR 0007).
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use rooty_app::config_watch::load;
use rooty_app::connect::{AskpassSession, ConnectContext, session_command};
use rooty_ssh::askpass::Token;
use rooty_ssh::command::Sandbox;

fn hosts(text: &str) -> (tempfile::TempDir, Vec<rooty_inventory::Host>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join(".ssh")).unwrap();
    std::fs::write(dir.path().join(".ssh/config"), text).unwrap();
    let inv = load(&dir.path().join(".ssh/config"), dir.path()).inventory;
    (dir, inv.hosts)
}

fn ctx(dir: &std::path::Path, sandbox: Sandbox) -> ConnectContext {
    ConnectContext {
        sandbox,
        ssh_program: PathBuf::from("/usr/bin/ssh"),
        config_file: dir.join(".ssh/config"),
        default_config: dir.join(".ssh/config"),
        askpass_program: Some(PathBuf::from("/opt/rooty/rooty")),
        display_set: true,
    }
}

fn args(cmd: &rooty_ssh::command::SshCommand) -> Vec<String> {
    cmd.argv()
        .1
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn keepalives_only_when_the_host_sets_none() {
    let (d, h) = hosts("Host web\n    HostName 10.0.0.1\nHost db\n    ServerAliveInterval 60\n");
    let c = ctx(d.path(), Sandbox::None);
    let web = args(&session_command(&h[0], &c, None));
    assert_eq!(
        web,
        [
            "-o",
            "ServerAliveInterval=3",
            "-o",
            "ServerAliveCountMax=3",
            "--",
            "web"
        ]
    );
    let db = args(&session_command(&h[1], &c, None));
    assert_eq!(
        db,
        ["--", "db"],
        "the user's keep-alive is kept, and the default config needs no -F"
    );
}

#[test]
fn a_chosen_config_and_askpass() {
    let (d, h) = hosts("Host web\n    ServerAliveInterval 30\n");
    let mut c = ctx(d.path(), Sandbox::None);
    c.default_config = PathBuf::from("/home/u/.ssh/config");
    let token = Token::generate().unwrap();
    let a = AskpassSession {
        token: token.clone(),
        endpoint: "/run/rooty/askpass-1.sock".into(),
    };
    let cmd = session_command(&h[0], &c, Some(&a));
    assert_eq!(args(&cmd)[0], "-F");
    let env: Vec<(String, String)> = cmd
        .envs()
        .iter()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    assert_eq!(get("SSH_ASKPASS"), Some("/opt/rooty/rooty"));
    assert_eq!(get("SSH_ASKPASS_REQUIRE"), Some("prefer"));
    assert_eq!(get("ROOTY_ASKPASS_TOKEN"), Some(token.as_str()));
    assert_eq!(cmd.argv().0.to_string_lossy(), "/usr/bin/ssh");
}

#[test]
fn flatpak_sessions_run_on_the_host_with_the_resize_wrapper() {
    let (d, h) = hosts("Host web\n    ServerAliveInterval 30\n");
    let cmd = session_command(&h[0], &ctx(d.path(), Sandbox::Flatpak), None);
    let (prog, a) = cmd.argv();
    assert_eq!(prog.to_string_lossy(), "flatpak-spawn");
    assert!(a.iter().any(|x| x == "--host"));
    assert!(a.iter().any(|x| x == "sh") && a.iter().any(|x| x == "/usr/bin/ssh"));
    assert!(cmd.resize_signal(), "SIGUSR1 after each resize");
}
