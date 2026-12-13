//! T075: askpass helper contract — per-session token, saved secret or own prompt for
//! password/passphrase prompts only, one store attempt per connection attempt, locked store
//! falls back without touching the entry, never for probes (contracts/askpass-helper.md;
//! FR-017, FR-017f).
#![allow(clippy::unwrap_used)]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use rooty_ssh::askpass::{
    Broker, FLATPAK_WRAPPER_SCRIPT, Request, SOCKET_ENV, SecretPrompt, TOKEN_ENV, Token, is_helper,
    listen, run_helper, session_env, write_flatpak_wrapper,
};
use rooty_ssh::command::{Sandbox, SshCommand};
use rooty_ssh::keyring::{Account, Credentials, SecretStore, StoreError};

#[derive(Default)]
struct Store {
    secrets: Mutex<BTreeMap<String, String>>,
    locked: Mutex<bool>,
    gets: AtomicUsize,
}

impl SecretStore for Store {
    fn get(&self, a: &Account) -> Result<Option<rooty_ssh::keyring::Secret>, StoreError> {
        self.gets.fetch_add(1, Ordering::SeqCst);
        if *self.locked.lock().unwrap() {
            return Err(StoreError::Locked);
        }
        Ok(self
            .secrets
            .lock()
            .unwrap()
            .get(&a.name())
            .cloned()
            .map(Into::into))
    }
    fn set(&self, a: &Account, s: &str) -> Result<(), StoreError> {
        self.secrets.lock().unwrap().insert(a.name(), s.into());
        Ok(())
    }
    fn delete(&self, a: &Account) -> Result<(), StoreError> {
        self.secrets.lock().unwrap().remove(&a.name());
        Ok(())
    }
    fn status(&self) -> Result<(), StoreError> {
        Ok(())
    }
}

/// The UI prompt: answers `typed` (or cancels when `None`) and counts calls.
struct Prompt {
    typed: Mutex<Option<String>>,
    asked: AtomicUsize,
}

impl SecretPrompt for Prompt {
    fn ask(
        &self,
        _host: &str,
        _account: &Account,
        _prompt: &str,
    ) -> Option<rooty_ssh::keyring::Secret> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.typed.lock().unwrap().clone().map(Into::into)
    }
}

fn setup(
    saved: Option<&str>,
) -> (
    Arc<Broker>,
    Arc<Store>,
    Arc<Prompt>,
    Arc<Mutex<Credentials>>,
) {
    let store = Arc::new(Store::default());
    let mut creds = Credentials::default();
    if let Some(s) = saved {
        creds
            .save(
                &*store,
                Account::Password {
                    host: "web1".into(),
                },
                s,
            )
            .unwrap();
    }
    let creds = Arc::new(Mutex::new(creds));
    let prompt = Arc::new(Prompt {
        typed: Mutex::new(Some("typed-secret".to_owned())),
        asked: AtomicUsize::new(0),
    });
    let broker = Arc::new(Broker::new(
        Arc::clone(&creds),
        store.clone(),
        prompt.clone(),
    ));
    (broker, store, prompt, creds)
}

fn req(token: &Token, prompt: &str) -> Request {
    Request {
        v: 1,
        token: token.as_str().to_owned(),
        prompt: prompt.to_owned(),
    }
}

const PW: &str = "deploy@web1.example.com's password: ";

#[test]
fn tokens_are_random_256_bit_hex() {
    let a = Token::generate().unwrap();
    let b = Token::generate().unwrap();
    assert_eq!(a.as_str().len(), 64);
    assert!(a.as_str().chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
    assert_eq!(format!("{a:?}"), "Token(…)", "never printed in logs");
}

#[test]
fn saved_secrets_answer_once_then_the_user_is_asked() {
    let (broker, store, prompt, _) = setup(Some("saved-secret"));
    let t = broker.register("web1").unwrap();
    assert_eq!(
        broker.answer(&req(&t, PW)).as_deref().map(String::as_str),
        Some("saved-secret")
    );
    // Saved secret was wrong: ssh asks again; the user is asked instead of looping.
    assert_eq!(
        broker.answer(&req(&t, PW)).as_deref().map(String::as_str),
        Some("typed-secret")
    );
    assert_eq!(prompt.asked.load(Ordering::SeqCst), 1);
    assert_eq!(store.gets.load(Ordering::SeqCst), 1);
    assert_eq!(
        broker.revoke(&t),
        Some((
            Account::Password {
                host: "web1".into()
            },
            "typed-secret".to_owned().into()
        )),
        "typed secret offered for saving after connecting"
    );
    assert_eq!(
        broker.answer(&req(&t, PW)),
        None,
        "revoked tokens are refused"
    );
}

#[test]
fn a_locked_store_is_tried_once_then_falls_back() {
    let (broker, store, prompt, creds) = setup(Some("saved-secret"));
    *store.locked.lock().unwrap() = true;
    let t = broker.register("web1").unwrap();
    assert_eq!(
        broker.answer(&req(&t, PW)).as_deref().map(String::as_str),
        Some("typed-secret")
    );
    assert_eq!(
        broker.answer(&req(&t, PW)).as_deref().map(String::as_str),
        Some("typed-secret")
    );
    assert_eq!(
        store.gets.load(Ordering::SeqCst),
        1,
        "one unlock attempt per connection attempt"
    );
    assert_eq!(prompt.asked.load(Ordering::SeqCst), 2);
    assert!(creds.lock().unwrap().has_any("web1"), "entry untouched");
    assert_eq!(
        store
            .secrets
            .lock()
            .unwrap()
            .get("web1:password")
            .map(String::as_str),
        Some("saved-secret")
    );
    broker.new_attempt(&t);
    *store.locked.lock().unwrap() = false;
    assert_eq!(
        broker.answer(&req(&t, PW)).as_deref().map(String::as_str),
        Some("saved-secret"),
        "a new attempt may try again"
    );
}

#[test]
fn other_prompts_bad_tokens_and_cancel_are_refused() {
    let (broker, _, prompt, _) = setup(None);
    let t = broker.register("web1").unwrap();
    for p in [
        "Are you sure you want to continue connecting (yes/no/[fingerprint])? ",
        "Verification code: ",
    ] {
        assert_eq!(
            broker.answer(&req(&t, p)),
            None,
            "{p}: ssh asks in the terminal"
        );
    }
    let forged = Token::generate().unwrap();
    assert_eq!(broker.answer(&req(&forged, PW)), None);
    assert_eq!(
        broker.answer(&Request {
            v: 2,
            ..req(&t, PW)
        }),
        None
    );
    assert_eq!(prompt.asked.load(Ordering::SeqCst), 0);
    *prompt.typed.lock().unwrap() = None;
    assert_eq!(broker.answer(&req(&t, PW)), None, "cancelled dialog");
    assert_eq!(broker.revoke(&t), None, "nothing to offer");
}

#[test]
fn the_helper_talks_to_the_instance_over_the_session_socket() {
    let dir = tempfile::tempdir().unwrap();
    let (broker, _, _, _) = setup(Some("saved-secret"));
    let t = broker.register("web1").unwrap();
    let listener = listen(Arc::clone(&broker), &dir.path().join("rt"), &t).unwrap();
    let env = session_env(Path::new("/opt/rooty"), &t, listener.endpoint(), true);
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    assert_eq!(get("SSH_ASKPASS_REQUIRE").as_deref(), Some("prefer"));
    assert_eq!(get("SSH_ASKPASS").as_deref(), Some("/opt/rooty"));
    assert!(is_helper(&get));
    assert!(
        !is_helper(&|_: &str| None),
        "a normal launch is not helper mode"
    );

    let mut out = Vec::new();
    assert_eq!(run_helper(PW, &get, &mut out), 0);
    assert_eq!(String::from_utf8(out).unwrap(), "saved-secret\n");
    let mut out = Vec::new();
    assert_eq!(
        run_helper("Verification code: ", &get, &mut out),
        1,
        "refused → exit 1"
    );
    assert_eq!(out.len(), 0);

    listener.close();
    let mut out = Vec::new();
    assert_eq!(
        run_helper(PW, &get, &mut out),
        1,
        "socket closed with the session"
    );
    let missing = Cell::new(0);
    let no_socket = |k: &str| {
        missing.set(missing.get() + 1);
        (k == TOKEN_ENV).then(|| t.as_str().to_owned())
    };
    assert_eq!(run_helper(PW, &no_socket, &mut Vec::new()), 1);
    assert!(SOCKET_ENV.starts_with("ROOTY_"));
}

#[test]
fn probes_never_get_askpass() {
    let c = SshCommand::new(Sandbox::None).probe("web1", false);
    for (k, _) in c.envs() {
        let k = k.to_string_lossy();
        assert!(
            !k.starts_with("SSH_ASKPASS") && !k.starts_with("ROOTY_ASKPASS"),
            "{k}"
        );
    }
    assert!(
        c.argv().1.iter().any(|a| a == "BatchMode=yes"),
        "BatchMode also disables askpass"
    );
}

#[test]
fn the_flatpak_wrapper_runs_rooty_in_the_sandbox() {
    let dir = tempfile::tempdir().unwrap();
    let path = write_flatpak_wrapper(dir.path()).unwrap();
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        FLATPAK_WRAPPER_SCRIPT
    );
    assert!(FLATPAK_WRAPPER_SCRIPT.contains("flatpak run --command=rooty dev.rooty.Rooty \"$@\""));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}

#[test]
fn a_typed_secret_is_offered_once_it_has_settled() {
    let (broker, _, _, _) = setup(None);
    let t = broker.register("web1").unwrap();
    assert!(!broker.has_typed(&t));
    assert_eq!(
        broker.answer(&req(&t, PW)).as_deref().map(String::as_str),
        Some("typed-secret")
    );
    assert!(broker.has_typed(&t));
    assert_eq!(
        broker.take_settled(&t, std::time::Duration::from_secs(3600)),
        None,
        "not yet settled: ssh may still ask again"
    );
    let taken = broker.take_settled(&t, std::time::Duration::ZERO);
    assert_eq!(
        taken.map(|(_, s)| s).as_deref().map(String::as_str),
        Some("typed-secret")
    );
    assert_eq!(
        broker.take_settled(&t, std::time::Duration::ZERO),
        None,
        "offered once"
    );
    assert!(!broker.has_typed(&t));
}
