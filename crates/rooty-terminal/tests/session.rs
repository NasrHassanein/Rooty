//! T079: session state machine — disconnect when `ssh` exits, how it ended, reconnect only
//! while the host is in the config, Enter to reconnect, never automatically (FR-017b,
//! FR-017h, FR-017j); and the PTY core running a real process.
#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant, SystemTime};

use rooty_settings::history::{EndReason, Failure};
use rooty_sshconfig::HostKeyPolicy;
use rooty_terminal::core::emulator::{Emulator, strip_escapes};
use rooty_terminal::core::pty::{Pty, Size, Spawn};
use rooty_terminal::core::session::{ReconnectBlocked, Session, SessionId, State, end_reason};

fn session() -> Session {
    Session::new(
        SessionId(1),
        "web1",
        HostKeyPolicy::Strict,
        SystemTime::UNIX_EPOCH,
    )
}

#[test]
fn connecting_connected_disconnected() {
    let mut s = session();
    assert_eq!(
        (s.state.clone(), s.title.as_str()),
        (State::Connecting, "web1")
    );
    assert_eq!(s.markers(), ["tab-connecting"]);
    assert!(s.close_needs_confirmation());
    assert!(s.on_output());
    assert!(!s.on_output());
    assert_eq!(s.can_reconnect(), Err(ReconnectBlocked::StillRunning));
    assert!(
        !s.enter_reconnects(),
        "Enter goes to the remote while connected"
    );
    let end = s.on_exit(Some(255), "Timeout, server web1 not responding.\r\n", false);
    assert_eq!(end, EndReason::NetworkLost);
    assert_eq!(
        s.state,
        State::Disconnected {
            exit_code: Some(255),
            end: EndReason::NetworkLost
        }
    );
    assert_eq!(s.markers(), ["tab-disconnected"], "text, not colour alone");
    assert!(s.enter_reconnects());
    assert!(!s.close_needs_confirmation());
    // Nothing reconnects by itself: only an explicit call does.
    assert!(matches!(s.state, State::Disconnected { .. }));
    s.reconnect(
        HostKeyPolicy::Strict,
        SystemTime::UNIX_EPOCH + Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!((s.state.clone(), s.attempt), (State::Connecting, 2));
}

#[test]
fn reconnect_needs_the_host_in_the_config() {
    let mut s = session();
    s.on_output();
    s.set_host_in_config(false);
    assert_eq!(s.state, State::Connected, "the running session continues");
    assert_eq!(s.markers(), ["tab-host-not-in-config"]);
    s.on_exit(Some(0), "", false);
    assert_eq!(s.can_reconnect(), Err(ReconnectBlocked::HostNotInConfig));
    assert_eq!(
        ReconnectBlocked::HostNotInConfig.message_id(),
        "tab-host-not-in-config-explain"
    );
    assert!(
        s.reconnect(HostKeyPolicy::Strict, SystemTime::UNIX_EPOCH)
            .is_err()
    );
    s.set_host_in_config(true);
    assert!(
        s.reconnect(HostKeyPolicy::Strict, SystemTime::UNIX_EPOCH)
            .is_ok(),
        "the alias came back"
    );
}

#[test]
fn how_sessions_end() {
    assert_eq!(
        end_reason(Some(0), "logout\r\nConnection to web1 closed.", false, true),
        EndReason::UserClosed
    );
    assert_eq!(
        end_reason(None, "", true, true),
        EndReason::UserClosed,
        "tab closed"
    );
    assert_eq!(
        end_reason(
            Some(255),
            "Connection to web1 closed by remote host.",
            false,
            true
        ),
        EndReason::RemoteDisconnect
    );
    assert_eq!(
        end_reason(
            Some(255),
            "client_loop: send disconnect: Broken pipe",
            false,
            true
        ),
        EndReason::NetworkLost
    );
    // A password prompt is output, but a rejected login is still a failure to connect.
    assert_eq!(
        end_reason(
            Some(255),
            "deploy@web1's password: \r\nPermission denied (publickey,password).",
            false,
            true
        ),
        EndReason::Failed(Failure::AuthRejected)
    );
    assert_eq!(
        end_reason(
            Some(255),
            "ssh: connect to host web1 port 22: Connection refused",
            false,
            false
        ),
        EndReason::Failed(Failure::Unreachable)
    );
    assert_eq!(
        end_reason(Some(255), "Host key verification failed.", false, true),
        EndReason::Failed(Failure::HostKeyRejected)
    );
    assert_eq!(
        end_reason(
            Some(255),
            "@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @",
            false,
            false
        ),
        EndReason::Failed(Failure::HostKeyChanged)
    );
    assert_eq!(
        end_reason(Some(255), "weird", false, false),
        EndReason::Failed(Failure::Other)
    );
    let mut s = session();
    assert_eq!(s.on_spawn_failed(), EndReason::Failed(Failure::SshMissing));
}

#[test]
fn relaxed_policies_mark_the_tab() {
    let s = Session::new(
        SessionId(2),
        "lab",
        HostKeyPolicy::Off,
        SystemTime::UNIX_EPOCH,
    );
    assert_eq!(s.markers(), ["tab-connecting", "host-key-off"]);
    let mut s = Session::new(
        SessionId(3),
        "new",
        HostKeyPolicy::AcceptNew,
        SystemTime::UNIX_EPOCH,
    );
    s.on_output();
    assert_eq!(s.markers(), ["host-key-accept-new"]);
}

#[test]
fn escape_sequences_are_removed_from_the_tail() {
    assert_eq!(
        strip_escapes("\u{1b}[1;31mred\u{1b}[0m\r\n\u{1b}]0;title\u{7}ok"),
        "red\nok"
    );
    assert_eq!(strip_escapes("a\u{1b}]8;;http://x\u{1b}\\b"), "ab");
}

fn script() -> Spawn {
    let (program, args): (&str, Vec<&str>) = if cfg!(windows) {
        ("cmd.exe", vec!["/c", "echo hello from pty & exit 3"])
    } else {
        ("sh", vec!["-c", "printf 'hello from pty\\n'; exit 3"])
    };
    Spawn {
        program: program.into(),
        args: args.into_iter().map(Into::into).collect(),
        env: Vec::new(),
        resize_signal: false,
    }
}

#[test]
fn a_real_process_runs_in_the_pty() {
    let size = Size { cols: 80, rows: 24 };
    let mut pty = Pty::spawn(&script(), size).unwrap();
    let mut emu = Emulator::new(size, 10);
    let mut session = session();
    let deadline = Instant::now() + Duration::from_secs(20);
    let exit = loop {
        assert!(Instant::now() < deadline, "the process did not finish");
        while let Ok(chunk) = pty.output().recv_timeout(Duration::from_millis(50)) {
            session.on_output();
            emu.feed(&chunk);
            for e in emu.take_events() {
                // ConPTY waits for terminal replies before it forwards output.
                if let alacritty_terminal::event::Event::PtyWrite(text) = e {
                    let _ = pty.write(text.as_bytes());
                }
            }
        }
        if let Some(code) = pty.try_wait().unwrap() {
            // Drain what is left.
            while let Ok(chunk) = pty.output().recv_timeout(Duration::from_millis(300)) {
                emu.feed(&chunk);
            }
            break code;
        }
    };
    assert_eq!(exit, 3);
    assert!(
        emu.screen_text()
            .iter()
            .any(|l| l.contains("hello from pty")),
        "{:?}",
        emu.screen_text()
    );
    assert!(emu.tail_text().contains("hello from pty"));
    assert_eq!(
        session.on_exit(Some(exit), &emu.tail_text(), false),
        EndReason::UserClosed
    );
}
