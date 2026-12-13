//! The askpass prompt waits for the UI's answer; a dismissed dialog or no answer in time
//! means "no secret" so `ssh` fails the login instead of hanging (FR-017f).
#![allow(clippy::unwrap_used)]

use std::time::Duration;

use rooty_app::secret_prompt::UiPrompt;
use rooty_ssh::askpass::SecretPrompt as _;
use rooty_ssh::keyring::Account;

fn account() -> Account {
    Account::Password {
        host: "web1".into(),
    }
}

#[test]
fn the_ui_answer_is_returned() {
    let (prompt, rx) = UiPrompt::new(Duration::from_secs(5));
    let ui = std::thread::spawn(move || {
        let req = rx.recv_blocking().unwrap();
        assert_eq!(req.host, "web1");
        assert_eq!(req.prompt, "Password: ");
        req.answer(Some("s3cret".to_owned().into()));
    });
    assert_eq!(
        prompt
            .ask("web1", &account(), "Password: ")
            .as_deref()
            .map(String::as_str),
        Some("s3cret")
    );
    ui.join().unwrap();
}

#[test]
fn dismissed_unanswered_or_no_ui_is_none() {
    let (prompt, rx) = UiPrompt::new(Duration::from_secs(5));
    let ui = std::thread::spawn(move || drop(rx.recv_blocking().unwrap()));
    assert_eq!(
        prompt.ask("web1", &account(), "Password: "),
        None,
        "dismissed"
    );
    ui.join().unwrap();

    let (prompt, _rx) = UiPrompt::new(Duration::from_millis(50));
    assert_eq!(
        prompt.ask("web1", &account(), "Password: "),
        None,
        "timed out"
    );

    let (prompt, rx) = UiPrompt::new(Duration::from_secs(5));
    drop(rx);
    assert_eq!(
        prompt.ask("web1", &account(), "Password: "),
        None,
        "UI gone"
    );
}
