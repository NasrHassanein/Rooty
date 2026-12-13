//! The askpass secret prompt (FR-017f): the broker runs on the askpass listener thread and
//! must wait for the user. [`UiPrompt`] hands each question to the UI through a channel and
//! blocks until the dialog answers (or is dismissed, which answers `None`).

use std::sync::mpsc;
use std::time::Duration;

use rooty_ssh::askpass::SecretPrompt;
use rooty_ssh::keyring::Account;
use rooty_ssh::keyring::Secret;

/// Longest wait for the user before `ssh` is told "no secret" (it then fails the login).
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(300);

/// One question for the UI.
#[derive(Debug)]
pub struct SecretRequest {
    /// Host of the session.
    pub host: String,
    /// What is asked for.
    pub account: Account,
    /// The prompt text `ssh` printed.
    pub prompt: String,
    reply: mpsc::SyncSender<Option<Secret>>,
}

impl SecretRequest {
    /// Answers the question. Dropping the request without answering means "cancelled".
    pub fn answer(self, secret: Option<Secret>) {
        let _ = self.reply.send(secret);
    }
}

/// The broker's prompt: forwards questions to the UI.
#[derive(Debug, Clone)]
pub struct UiPrompt {
    tx: async_channel::Sender<SecretRequest>,
    timeout: Duration,
}

impl UiPrompt {
    /// A prompt and the receiver the UI reads questions from.
    #[must_use]
    pub fn new(timeout: Duration) -> (Self, async_channel::Receiver<SecretRequest>) {
        let (tx, rx) = async_channel::unbounded();
        (Self { tx, timeout }, rx)
    }
}

impl SecretPrompt for UiPrompt {
    fn ask(&self, host: &str, account: &Account, prompt: &str) -> Option<Secret> {
        let (reply, answer) = mpsc::sync_channel(1);
        let request = SecretRequest {
            host: host.to_owned(),
            account: account.clone(),
            prompt: prompt.to_owned(),
            reply,
        };
        self.tx.send_blocking(request).ok()?;
        answer.recv_timeout(self.timeout).ok().flatten()
    }
}
