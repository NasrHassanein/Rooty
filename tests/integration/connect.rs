//! T088: real sessions against the OpenSSH container fixture — connect, jump host, unknown
//! key, password prompt through Rooty's askpass, the failure reason of every failure type
//! including a failing jump hop, and disconnect/reconnect (FR-015, FR-016; SC-006).
//!
//! Start the fixture first: `tests/fixtures/sshd/up.sh`; run with
//! `cargo test -p rooty-terminal --test connect -- --ignored`. Linux/macOS only (the fixture
//! needs containers).
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use rooty_settings::history::{EndReason, Failure};
use rooty_ssh::askpass::{Broker, SecretPrompt, listen, session_env};
use rooty_ssh::command::{Sandbox, SshCommand};
use rooty_ssh::host_keys::{FailedHop, failed_hop};
use rooty_ssh::keyring::{Account, Credentials, SecretStore, StoreError};
use rooty_sshconfig::HostKeyPolicy;
use rooty_terminal::core::emulator::Emulator;
use rooty_terminal::core::pty::{Pty, Size, Spawn};
use rooty_terminal::core::session::{Session, SessionId, State};

const SIZE: Size = Size {
    cols: 100,
    rows: 30,
};
const PROMPT: &str = "ROOTY_FIXTURE_OK";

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
         Host dead-jump-hop\n    HostName 127.0.0.1\n    Port 2201\n    ProxyJump dead\n\
         Host behind-jump-dead\n    HostName nowhere-target\n    Port 22\n    ProxyJump fixture-jump\n\
         Host changed-key\n    HostName 127.0.0.1\n    Port 2202\n    HostKeyAlias target\n\
         Host pw-once\n    HostName 127.0.0.1\n    Port 2203\n    NumberOfPasswordPrompts 1\n\
         Host unknown-ask\n    HostName 127.0.0.1\n    Port 2201\n    HostKeyAlias rooty-unknown-ask\n    StrictHostKeyChecking ask\n    UserKnownHostsFile {own}\n    User rooty\n    IdentityFile {k}/client_ed25519\n    IdentitiesOnly yes\n\
         Host dead dead-jump-hop behind-jump-dead changed-key\n{common}\
         Host pw-once\n    User rooty\n    PubkeyAuthentication no\n    UserKnownHostsFile {k}/known_hosts\n    HostKeyAlias [127.0.0.1]:2203\n",
        cfg = fx.join("config").display(),
        k = keys.display(),
        own = dir.join("known_hosts").display(),
    );
    let path = dir.join("config");
    std::fs::write(&path, text).unwrap();
    path
}

struct Run {
    pty: Pty,
    emu: Emulator,
    session: Session,
    exit: Option<u32>,
}

impl Run {
    fn start(config: &Path, alias: &str, env: &[(String, String)]) -> Self {
        let mut cmd = SshCommand::new(Sandbox::None)
            .config_file(config)
            .session(alias, None);
        for (k, v) in env {
            cmd = cmd.env(k, v);
        }
        let pty = Pty::spawn(&Spawn::from_ssh(&cmd), SIZE).unwrap();
        let session = Session::new(
            SessionId(1),
            alias,
            HostKeyPolicy::Strict,
            SystemTime::now(),
        );
        Self {
            pty,
            emu: Emulator::new(SIZE, 1000),
            session,
            exit: None,
        }
    }

    /// Pumps output until `pred(screen)` holds or the process exits; true if `pred` held.
    fn wait_for(&mut self, pred: impl Fn(&str) -> bool, timeout: Duration) -> bool {
        let until = Instant::now() + timeout;
        while Instant::now() < until {
            while let Ok(bytes) = self.pty.output().try_recv() {
                self.session.on_output();
                self.emu.feed(&bytes);
                // Answer terminal queries (as the app does) so nothing stalls.
                for e in self.emu.take_events() {
                    if let alacritty_terminal::event::Event::PtyWrite(r) = e {
                        self.pty.write(r.as_bytes()).unwrap();
                    }
                }
            }
            if pred(&self.emu.screen_text().join("\n")) {
                return true;
            }
            if self.exit.is_none() {
                self.exit = self.pty.try_wait().unwrap();
            }
            if let Some(_code) = self.exit {
                // Drain what is left, then give up.
                std::thread::sleep(Duration::from_millis(100));
                while let Ok(bytes) = self.pty.output().try_recv() {
                    self.emu.feed(&bytes);
                }
                return pred(&self.emu.screen_text().join("\n"));
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn type_line(&mut self, line: &str) {
        self.pty.write(format!("{line}\r").as_bytes()).unwrap();
    }

    /// Waits for exit and returns how the session ended.
    fn end(&mut self) -> EndReason {
        assert!(
            !self.wait_for(|_| false, Duration::from_secs(20)) && self.exit.is_some(),
            "ssh did not exit"
        );
        let tail = self.emu.tail_text();
        self.session.on_exit(self.exit, &tail, false)
    }

    fn shell_works(&mut self) -> bool {
        self.type_line(&format!("echo {}", PROMPT.to_lowercase().to_uppercase()));
        self.wait_for(
            |s| s.lines().any(|l| l.trim() == PROMPT),
            Duration::from_secs(20),
        )
    }
}

#[test]
#[ignore = "needs the sshd fixture (tests/fixtures/sshd/up.sh)"]
fn connect_and_log_out() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let mut run = Run::start(&cfg, "target", &[]);
    assert!(run.shell_works(), "screen: {:?}", run.emu.screen_text());
    assert_eq!(run.session.state, State::Connected);
    run.type_line("exit");
    assert_eq!(run.end(), EndReason::UserClosed);
    assert_eq!(run.exit, Some(0));
}

#[test]
#[ignore = "needs the sshd fixture (tests/fixtures/sshd/up.sh)"]
fn connect_through_a_jump_host() {
    let dir = tempfile::tempdir().unwrap();
    let mut run = Run::start(&config(dir.path()), "via-jump", &[]);
    assert!(run.shell_works(), "screen: {:?}", run.emu.screen_text());
    run.type_line("hostname; exit");
    assert_eq!(run.end(), EndReason::UserClosed);
}

#[test]
#[ignore = "needs the sshd fixture (tests/fixtures/sshd/up.sh)"]
fn unknown_keys_are_asked_about_in_the_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    // Strict checking refuses without asking.
    let mut run = Run::start(&cfg, "unknown-key", &[]);
    assert_eq!(run.end(), EndReason::Failed(Failure::HostKeyRejected));
    // `ask`: ssh asks in the terminal; "no" refuses, "yes" connects and ssh records the key.
    let mut run = Run::start(&cfg, "unknown-ask", &[]);
    assert!(
        run.wait_for(
            |s| s.contains("continue connecting"),
            Duration::from_secs(20)
        ),
        "ssh asks: {:?}",
        run.emu.screen_text()
    );
    run.type_line("no");
    assert_eq!(run.end(), EndReason::Failed(Failure::HostKeyRejected));
    assert_eq!(run.exit, Some(255));
    let mut run = Run::start(&cfg, "unknown-ask", &[]);
    assert!(run.wait_for(
        |s| s.contains("continue connecting"),
        Duration::from_secs(20)
    ));
    run.type_line("yes");
    assert!(run.shell_works(), "screen: {:?}", run.emu.screen_text());
    run.type_line("exit");
    assert_eq!(run.end(), EndReason::UserClosed);
    let known = std::fs::read_to_string(dir.path().join("known_hosts")).unwrap();
    assert!(
        known.contains("rooty-unknown-ask") || known.starts_with('|'),
        "ssh wrote the key: {known}"
    );
}

struct TypedPassword {
    answer: &'static str,
    asked: AtomicUsize,
}

impl SecretPrompt for TypedPassword {
    fn ask(
        &self,
        host: &str,
        account: &Account,
        _prompt: &str,
    ) -> Option<rooty_ssh::keyring::Secret> {
        assert_eq!(
            account,
            &Account::Password {
                host: host.to_owned()
            }
        );
        self.asked.fetch_add(1, Ordering::SeqCst);
        Some(self.answer.to_owned().into())
    }
}

struct NoStore;

impl SecretStore for NoStore {
    fn get(&self, _: &Account) -> Result<Option<rooty_ssh::keyring::Secret>, StoreError> {
        Ok(None)
    }
    fn set(&self, _: &Account, _: &str) -> Result<(), StoreError> {
        Ok(())
    }
    fn delete(&self, _: &Account) -> Result<(), StoreError> {
        Ok(())
    }
    fn status(&self) -> Result<(), StoreError> {
        Ok(())
    }
}

/// The built `rooty` binary: `ROOTY_BIN`, or the first `rooty` file in a folder above this
/// test executable (cargo builds it for the app's tests).
fn rooty_binary() -> PathBuf {
    if let Some(p) = std::env::var_os("ROOTY_BIN") {
        return PathBuf::from(p);
    }
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .skip(1)
        .map(|d| d.join("rooty"))
        .find(|p| p.is_file())
        .unwrap_or_else(|| {
            panic!(
                "build the app first: cargo build -p rooty-app (from {})",
                exe.display()
            )
        })
}

fn password_session(
    alias: &str,
    answer: &'static str,
) -> (Run, Arc<TypedPassword>, Arc<Broker>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let prompt = Arc::new(TypedPassword {
        answer,
        asked: AtomicUsize::new(0),
    });
    let broker = Arc::new(Broker::new(
        Arc::new(Mutex::new(Credentials::default())),
        Arc::new(NoStore),
        prompt.clone(),
    ));
    let token = broker.register(alias).unwrap();
    let listener = listen(Arc::clone(&broker), &dir.path().join("rt"), &token).unwrap();
    let env = session_env(
        &rooty_binary(),
        &token,
        listener.endpoint(),
        std::env::var_os("DISPLAY").is_some(),
    );
    std::mem::forget(listener); // lives until the test process ends
    (Run::start(&cfg, alias, &env), prompt, broker, dir)
}

#[test]
#[ignore = "needs the sshd fixture (tests/fixtures/sshd/up.sh)"]
fn passwords_are_asked_through_rootys_prompt() {
    let (mut run, prompt, _broker, _dir) = password_session("pwonly", "rooty-test");
    assert!(run.shell_works(), "screen: {:?}", run.emu.screen_text());
    assert_eq!(prompt.asked.load(Ordering::SeqCst), 1);
    run.type_line("exit");
    assert_eq!(run.end(), EndReason::UserClosed);
}

#[test]
#[ignore = "needs the sshd fixture (tests/fixtures/sshd/up.sh)"]
fn every_failure_has_its_reason() {
    let (mut run, prompt, _broker, _dir) = password_session("pw-once", "wrong");
    assert_eq!(run.end(), EndReason::Failed(Failure::AuthRejected));
    assert_eq!(prompt.asked.load(Ordering::SeqCst), 1);

    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let mut run = Run::start(&cfg, "dead", &[]);
    assert_eq!(run.end(), EndReason::Failed(Failure::Unreachable));

    let mut run = Run::start(&cfg, "changed-key", &[]);
    assert_eq!(run.end(), EndReason::Failed(Failure::HostKeyChanged));

    // Failing jump hop: the jump host itself is down…
    let mut run = Run::start(&cfg, "dead-jump-hop", &[]);
    assert_eq!(run.end(), EndReason::Failed(Failure::Unreachable));
    assert!(
        matches!(
            failed_hop(&run.emu.tail_text()),
            Some(FailedHop::Connect { port: 2299, .. })
        ),
        "names the jump hop: {}",
        run.emu.tail_text()
    );
    // …or it is up but cannot reach the target.
    let mut run = Run::start(&cfg, "behind-jump-dead", &[]);
    assert_eq!(run.end(), EndReason::Failed(Failure::Unreachable));
    assert!(matches!(
        failed_hop(&run.emu.tail_text()),
        Some(FailedHop::Forward { .. })
    ));
}

#[test]
#[ignore = "needs the sshd fixture (tests/fixtures/sshd/up.sh)"]
fn disconnect_then_reconnect() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = config(dir.path());
    let mut run = Run::start(&cfg, "target", &[]);
    assert!(run.shell_works());
    // The server side ends the connection (sshd for this session is killed).
    run.type_line("kill -9 $PPID");
    let end = run.end();
    assert!(
        matches!(end, EndReason::RemoteDisconnect | EndReason::NetworkLost),
        "{end:?}"
    );
    assert_eq!(run.exit, Some(255));
    assert!(run.session.enter_reconnects());
    assert_eq!(run.session.can_reconnect(), Ok(()));
    run.session
        .reconnect(HostKeyPolicy::Strict, SystemTime::now())
        .unwrap();
    assert_eq!(run.session.state, State::Connecting);
    assert_eq!(run.session.attempt, 2);
    let mut again = Run::start(&cfg, "target", &[]);
    assert!(again.shell_works());
    again.type_line("exit");
    assert_eq!(again.end(), EndReason::UserClosed);
}
