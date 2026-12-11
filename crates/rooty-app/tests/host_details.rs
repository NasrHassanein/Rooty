//! T055: host details — effective settings, source file and line, Match note, host-key policy
//! explanation, and the on-demand `ssh -G` result and its error message (FR-004, FR-016c).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::time::Duration;

use rooty_app::config_watch::load;
use rooty_app::host_details::{
    SSH_G_TIMEOUT, SshG, SshGError, parse_ssh_g, policy_explanation_id, rows, run_ssh_g,
    source_text,
};
use rooty_app::i18n::I18n;
use rooty_ssh::command::{Sandbox, SshCommand};
use rooty_sshconfig::HostKeyPolicy;

const CONFIG: &str = "\
Host *\n  ServerAliveInterval 30\n\
Host web web.alias\n  HostName web.example.com\n  User deploy\n  Port 2222\n  ProxyJump bastion\n  IdentityFile ~/.ssh/id_web\n  StrictHostKeyChecking accept-new\n  #rooty:tags prod\n\
Host lab\n  UserKnownHostsFile /dev/null\n\
Match exec \"true\"\n  User matched\n";

fn hosts() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    rooty_inventory::Inventory,
) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().to_owned();
    fs::create_dir(home.join(".ssh")).unwrap();
    fs::write(home.join(".ssh/config"), CONFIG).unwrap();
    let inv = load(&home.join(".ssh/config"), &home).inventory;
    (dir, home, inv)
}

#[test]
fn effective_settings_and_source() {
    let (_d, home, inv) = hosts();
    let web = inv.get("web").unwrap();
    let r = rows(web, "me");
    let get = |id: &str| {
        r.iter()
            .find(|row| row.label_id == id)
            .map(|row| row.value.as_str())
    };
    assert_eq!(get("details-hostname"), Some("web.example.com"));
    assert_eq!(get("details-user"), Some("deploy"));
    assert_eq!(get("details-port"), Some("2222"));
    assert_eq!(get("details-aliases"), Some("web, web.alias"));
    assert_eq!(get("details-proxy-jump"), Some("bastion"));
    assert_eq!(get("details-identity-files"), Some("~/.ssh/id_web"));
    assert_eq!(
        get("details-server-alive-interval"),
        Some("30"),
        "from Host *"
    );
    assert_eq!(get("details-tags"), Some("prod"));
    assert_eq!(
        get("details-known-hosts-command"),
        None,
        "unset values left out"
    );
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(source_text(web, &home), format!("~{sep}.ssh{sep}config:3"));
    let lab = inv.get("lab").unwrap();
    assert_eq!(rows(lab, "me")[1].value, "me", "OS user when none is set");
}

#[test]
fn match_note_and_policy_explanations() {
    let (_d, _home, inv) = hosts();
    assert!(
        inv.get("web").unwrap().match_dependent,
        "Match exec is decided at connect time"
    );
    assert_eq!(
        policy_explanation_id(inv.get("web").unwrap().host_key_policy),
        Some("host-key-accept-new-explain")
    );
    assert_eq!(
        policy_explanation_id(inv.get("lab").unwrap().host_key_policy),
        Some("host-key-off-explain")
    );
    assert_eq!(policy_explanation_id(HostKeyPolicy::Strict), None);
    let i18n = I18n::new(Some("en-US")).unwrap();
    for id in [
        "host-key-accept-new-explain",
        "host-key-off-explain",
        "host-match-note",
        "ssh-g-failed",
        "ssh-g-failed-code",
        "ssh-g-not-started",
        "ssh-g-timed-out",
    ] {
        assert!(i18n.has(id), "{id}");
    }
}

#[test]
fn ssh_g_output_parsing() {
    let out = "user deploy\nhostname web.example.com\nport 2222\nidentityfile ~/.ssh/id_a\nidentityfile ~/.ssh/id_b\nproxycommand none\n\n";
    let p = parse_ssh_g(out);
    assert_eq!(p.len(), 6);
    assert_eq!(p[0], ("user".into(), "deploy".into()));
    assert_eq!(p[4], ("identityfile".into(), "~/.ssh/id_b".into()));
}

#[test]
fn ssh_g_errors_have_messages() {
    let missing = SshCommand::new(Sandbox::None)
        .program("/no/such/ssh-binary")
        .print_config("x");
    let SshG::Failed(e @ SshGError::NotStarted(_)) = run_ssh_g(&missing, SSH_G_TIMEOUT) else {
        panic!()
    };
    assert_eq!(e.message().0, "ssh-g-not-started");
    let failed = SshGError::Failed {
        code: Some(255),
        message: String::new(),
    };
    assert_eq!(
        failed.message(),
        ("ssh-g-failed-code", vec![("code", "255".to_owned())])
    );
}

fn have_ssh() -> bool {
    std::process::Command::new("ssh").arg("-V").output().is_ok()
}

#[test]
fn real_ssh_g_result_and_error() {
    if !have_ssh() {
        eprintln!("ssh not installed; skipped");
        return;
    }
    let (_d, home, _) = hosts();
    let ok = SshCommand::new(Sandbox::None)
        .config_file(&home.join(".ssh/config"))
        .print_config("web");
    let SshG::Done(pairs) = run_ssh_g(&ok, SSH_G_TIMEOUT) else {
        panic!("ssh -G failed")
    };
    let get = |k: &str| pairs.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str());
    assert_eq!(get("hostname"), Some("web.example.com"));
    assert_eq!(get("port"), Some("2222"));

    let bad = SshCommand::new(Sandbox::None)
        .config_file(Path::new("/no/such/config"))
        .print_config("web");
    let SshG::Failed(SshGError::Failed { message, .. }) = run_ssh_g(&bad, SSH_G_TIMEOUT) else {
        panic!()
    };
    assert!(!message.is_empty(), "first stderr line is shown");
}

#[cfg(unix)]
#[test]
fn ssh_g_is_stopped_after_the_time_limit() {
    let slow = SshCommand::new(Sandbox::None).program("sleep").arg("5");
    assert_eq!(
        run_ssh_g(&slow, Duration::from_millis(200)),
        SshG::Failed(SshGError::TimedOut)
    );
}
