//! T086: tabs as data — titles, text markers (connecting, disconnected, host no longer in
//! config, host-key policy), close and quit confirmation, reconnect states, order and the
//! saved layout (FR-016c, FR-017b, FR-017d, FR-017h, FR-017j).
#![allow(clippy::unwrap_used)]

use std::time::SystemTime;

use rooty_app::tabs::{Close, Tabs};
use rooty_settings::history::{EndReason, Failure};
use rooty_sshconfig::HostKeyPolicy;
use rooty_terminal::core::session::ReconnectBlocked;

fn now() -> SystemTime {
    SystemTime::now()
}

#[test]
fn titles_and_markers() {
    let mut tabs = Tabs::default();
    let id = tabs.open("web1", HostKeyPolicy::Strict, true, now());
    assert_eq!(tabs.get(id).unwrap().title(), "web1");
    assert_eq!(tabs.markers(id), ["tab-connecting"]);
    let t = tabs.get_mut(id).unwrap();
    t.session.on_output();
    t.remote_title = Some("deploy@web1: ~/app".into());
    assert_eq!(tabs.get(id).unwrap().title(), "web1 — deploy@web1: ~/app");
    assert_eq!(
        tabs.markers(id).len(),
        0,
        "connected strict host: no marker"
    );
    let off = tabs.open("lab", HostKeyPolicy::Off, true, now());
    let new = tabs.open("lab2", HostKeyPolicy::AcceptNew, true, now());
    assert!(tabs.markers(off).contains(&"host-key-off"));
    assert!(tabs.markers(new).contains(&"host-key-accept-new"));
    tabs.get_mut(id).unwrap().remote_title = Some("x".repeat(200));
    assert!(
        tabs.get(id).unwrap().title().chars().count() < 70,
        "long remote titles are cut"
    );
}

#[test]
fn closing_live_sessions_asks_first() {
    let mut tabs = Tabs::default();
    let a = tabs.open("a", HostKeyPolicy::Strict, true, now());
    let b = tabs.open("b", HostKeyPolicy::Strict, true, now());
    assert_eq!(tabs.live_sessions(), 2, "quitting asks");
    assert_eq!(
        tabs.request_close(a),
        Close::Confirm,
        "connecting counts as live"
    );
    tabs.get_mut(b)
        .unwrap()
        .session
        .on_exit(Some(255), "Connection refused", false);
    assert_eq!(tabs.live_sessions(), 1);
    assert_eq!(
        tabs.request_close(b),
        Close::Closed,
        "a disconnected tab closes at once"
    );
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs.active(), Some(a));
    assert_eq!(tabs.request_close(b), Close::Unknown);
}

#[test]
fn reconnect_follows_the_state_and_the_config() {
    let mut tabs = Tabs::default();
    let id = tabs.open("web1", HostKeyPolicy::Strict, true, now());
    let t = tabs.get_mut(id).unwrap();
    assert_eq!(
        t.session.can_reconnect(),
        Err(ReconnectBlocked::StillRunning)
    );
    t.session.on_output();
    let end = t.session.on_exit(
        Some(255),
        "client_loop: send disconnect: Broken pipe",
        false,
    );
    assert_eq!(end, EndReason::NetworkLost);
    assert_eq!(tabs.markers(id), ["tab-disconnected"]);
    assert!(
        tabs.get(id).unwrap().session.enter_reconnects(),
        "Enter reconnects"
    );
    // The alias disappears from the config: marker, reconnect disabled with a reason.
    tabs.config_reloaded(&|h| h != "web1");
    assert_eq!(
        tabs.markers(id),
        ["tab-disconnected", "tab-host-not-in-config"]
    );
    assert_eq!(
        tabs.get(id).unwrap().session.can_reconnect(),
        Err(ReconnectBlocked::HostNotInConfig)
    );
    tabs.config_reloaded(&|_| true);
    assert_eq!(tabs.markers(id), ["tab-disconnected"], "it came back");
    let t = tabs.get_mut(id).unwrap();
    t.session.reconnect(HostKeyPolicy::Strict, now()).unwrap();
    assert_eq!(tabs.markers(id), ["tab-connecting"]);
    let failed = tabs.get_mut(id).unwrap().session.on_exit(
        Some(255),
        "Permission denied (publickey).",
        false,
    );
    assert_eq!(failed, EndReason::Failed(Failure::AuthRejected));
}

#[test]
fn order_activation_and_the_saved_layout() {
    let mut tabs = Tabs::default();
    let a = tabs.open("a", HostKeyPolicy::Strict, true, now());
    let b = tabs.open("b", HostKeyPolicy::Strict, true, now());
    let c = tabs.open("gone", HostKeyPolicy::Strict, false, now());
    let d = tabs.open("a", HostKeyPolicy::Strict, true, now());
    assert_eq!(tabs.active(), Some(d), "a new tab becomes active");
    tabs.cycle(true);
    assert_eq!(tabs.active(), Some(a), "wraps around");
    tabs.cycle(false);
    assert_eq!(tabs.active(), Some(d));
    tabs.activate_index(1);
    assert_eq!(tabs.active(), Some(b));
    tabs.move_tab(d, 0);
    let hosts: Vec<_> = tabs
        .tabs()
        .iter()
        .map(|t| t.session.host.as_str())
        .collect();
    assert_eq!(hosts, ["a", "a", "b", "gone"], "several tabs to one host");
    let layout = tabs.layout(now());
    assert_eq!(
        layout.tabs,
        ["a", "a", "b"],
        "hosts no longer in the config are not saved"
    );
    assert_eq!(layout.active_index, 2);
    tabs.activate(c);
    tabs.remove(c);
    assert_eq!(
        tabs.active(),
        Some(b),
        "the left neighbour when closing the last tab"
    );
}
