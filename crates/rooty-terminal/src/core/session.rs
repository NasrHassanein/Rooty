//! A terminal tab's session state (FR-017a, FR-017b, FR-017h, FR-017j; data-model.md
//! `Session`). Connecting → Connected (first output) → Disconnected (the `ssh` process
//! ended, including a keep-alive timeout after sleep, research R23). Reconnecting starts a
//! new process, only on request (button or Enter) and only while the host is in the config.

use std::time::SystemTime;

use rooty_settings::history::{EndReason, Failure};
use rooty_ssh::host_keys::{Diagnosis, diagnose, failed_hop};
use rooty_sshconfig::HostKeyPolicy;

/// Identifies a session while the app runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(pub u64);

/// Session state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// `ssh` started, nothing received yet.
    Connecting,
    /// Output arrived.
    Connected,
    /// The process ended.
    Disconnected {
        /// Its exit code, if it exited normally.
        exit_code: Option<u32>,
        /// How it ended.
        end: EndReason,
    },
}

/// Why reconnecting is not possible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconnectBlocked {
    /// The session is still running.
    StillRunning,
    /// The alias left the config ("host no longer in config", FR-017h).
    HostNotInConfig,
}

impl ReconnectBlocked {
    /// Fluent id of the explanation.
    #[must_use]
    pub fn message_id(self) -> &'static str {
        match self {
            Self::StillRunning => "tab-reconnect-running",
            Self::HostNotInConfig => "tab-host-not-in-config-explain",
        }
    }
}

/// One tab's session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// Id.
    pub id: SessionId,
    /// Host alias.
    pub host: String,
    /// Tab title (the alias; the remote may not change it).
    pub title: String,
    /// State.
    pub state: State,
    /// Whether the alias is in the current config.
    pub host_in_config: bool,
    /// The host's policy at connect time (tab marker, FR-016c).
    pub host_key_policy: HostKeyPolicy,
    /// When the current attempt started.
    pub started_at: SystemTime,
    /// 1 for the first connection, +1 per reconnect.
    pub attempt: u32,
}

/// Exit code `ssh` uses for its own errors.
pub const SSH_ERROR_EXIT: u32 = 255;

const NETWORK_LOST: &[&str] = &[
    "not responding",
    "Broken pipe",
    "Connection reset",
    "client_loop: send disconnect",
    "Software caused connection abort",
];

/// How a session ended, from the exit code and the last terminal output.
#[must_use]
pub fn end_reason(
    exit_code: Option<u32>,
    tail: &str,
    closed_by_user: bool,
    was_connected: bool,
) -> EndReason {
    if closed_by_user {
        return EndReason::UserClosed;
    }
    if exit_code != Some(SSH_ERROR_EXIT) {
        // The remote shell ended (logout, exit): the user ended it.
        return if exit_code.is_some() || was_connected {
            EndReason::UserClosed
        } else {
            EndReason::Failed(Failure::Other)
        };
    }
    // These only happen before login, so they are failures even though output (the error
    // itself, or the host-key question) already arrived.
    match diagnose(tail) {
        Diagnosis::HostKeyChanged(_) => return EndReason::Failed(Failure::HostKeyChanged),
        Diagnosis::HostKeyNotTrusted => return EndReason::Failed(Failure::HostKeyRejected),
        Diagnosis::AuthRejected => return EndReason::Failed(Failure::AuthRejected),
        _ => {}
    }
    if failed_hop(tail).is_some() {
        return EndReason::Failed(Failure::Unreachable);
    }
    if NETWORK_LOST.iter().any(|m| tail.contains(m)) {
        return EndReason::NetworkLost;
    }
    match diagnose(tail) {
        Diagnosis::Unreachable if was_connected => EndReason::NetworkLost,
        Diagnosis::Unreachable => EndReason::Failed(Failure::Unreachable),
        _ if tail.contains("closed by remote host") || was_connected => EndReason::RemoteDisconnect,
        _ => EndReason::Failed(Failure::Other),
    }
}

impl Session {
    /// A new session, connecting.
    #[must_use]
    pub fn new(id: SessionId, host: &str, host_key_policy: HostKeyPolicy, now: SystemTime) -> Self {
        Self {
            id,
            host: host.to_owned(),
            title: host.to_owned(),
            state: State::Connecting,
            host_in_config: true,
            host_key_policy,
            started_at: now,
            attempt: 1,
        }
    }

    /// Output arrived. Returns whether the state changed.
    pub fn on_output(&mut self) -> bool {
        if self.state == State::Connecting {
            self.state = State::Connected;
            true
        } else {
            false
        }
    }

    /// `ssh` could not be started at all.
    pub fn on_spawn_failed(&mut self) -> EndReason {
        let end = EndReason::Failed(Failure::SshMissing);
        self.state = State::Disconnected {
            exit_code: None,
            end,
        };
        end
    }

    /// The process ended. `tail` is the last terminal output, `closed_by_user` whether the
    /// user closed the tab. Returns how it ended (for the history).
    pub fn on_exit(
        &mut self,
        exit_code: Option<u32>,
        tail: &str,
        closed_by_user: bool,
    ) -> EndReason {
        let end = end_reason(
            exit_code,
            tail,
            closed_by_user,
            self.state == State::Connected,
        );
        self.state = State::Disconnected { exit_code, end };
        end
    }

    /// A config reload: the alias is or is not in the config any more (FR-017h). The
    /// session itself continues either way.
    pub fn set_host_in_config(&mut self, present: bool) {
        self.host_in_config = present;
    }

    /// Whether Reconnect is available (button and Enter).
    ///
    /// # Errors
    /// Why not.
    pub fn can_reconnect(&self) -> Result<(), ReconnectBlocked> {
        if !matches!(self.state, State::Disconnected { .. }) {
            return Err(ReconnectBlocked::StillRunning);
        }
        if !self.host_in_config {
            return Err(ReconnectBlocked::HostNotInConfig);
        }
        Ok(())
    }

    /// Starts a new attempt (the caller spawns a new process).
    ///
    /// # Errors
    /// See [`Self::can_reconnect`].
    pub fn reconnect(
        &mut self,
        host_key_policy: HostKeyPolicy,
        now: SystemTime,
    ) -> Result<(), ReconnectBlocked> {
        self.can_reconnect()?;
        self.state = State::Connecting;
        self.host_key_policy = host_key_policy;
        self.started_at = now;
        self.attempt += 1;
        Ok(())
    }

    /// Whether Enter in the tab means "reconnect" (only while disconnected; otherwise it
    /// goes to the remote).
    #[must_use]
    pub fn enter_reconnects(&self) -> bool {
        matches!(self.state, State::Disconnected { .. })
    }

    /// Whether closing the tab needs confirmation (a live session would be cut).
    #[must_use]
    pub fn close_needs_confirmation(&self) -> bool {
        !matches!(self.state, State::Disconnected { .. })
    }

    /// Fluent ids of the tab's text markers, in display order.
    #[must_use]
    pub fn markers(&self) -> Vec<&'static str> {
        let mut m = Vec::new();
        match self.state {
            State::Connecting => m.push("tab-connecting"),
            State::Connected => {}
            State::Disconnected { .. } => m.push("tab-disconnected"),
        }
        if !self.host_in_config {
            m.push("tab-host-not-in-config");
        }
        match self.host_key_policy {
            HostKeyPolicy::Off => m.push("host-key-off"),
            HostKeyPolicy::AcceptNew => m.push("host-key-accept-new"),
            HostKeyPolicy::Strict => {}
        }
        m
    }
}
