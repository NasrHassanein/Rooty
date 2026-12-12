//! T122: power-state detection and its fallbacks — anything unknown counts as AC power and no
//! low-power mode, so metrics are never slowed or paused by a failed reading (FR-024a;
//! research R22).
#![allow(clippy::unwrap_used)]

use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use rooty_app::power::{
    POLL_EVERY, PowerState, Reading, from_pmset, from_profile, from_windows, read,
};

fn block_on<T>(fut: impl Future<Output = T>) -> T {
    let mut fut = pin!(fut);
    let mut cx = Context::from_waker(Waker::noop());
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Poll::Ready(v) = fut.as_mut().poll(&mut cx) {
            return v;
        }
        assert!(Instant::now() < deadline, "the reading took too long");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn unknown_means_ac_power_and_not_low_power() {
    assert_eq!(
        Reading::default().state(),
        PowerState {
            on_battery: false,
            low_power: false
        }
    );
    let only_battery = Reading {
        on_battery: Some(true),
        low_power: None,
    };
    assert_eq!(
        only_battery.state(),
        PowerState {
            on_battery: true,
            low_power: false
        }
    );
    let only_low_power = Reading {
        on_battery: None,
        low_power: Some(true),
    };
    assert_eq!(
        only_low_power.state(),
        PowerState {
            on_battery: false,
            low_power: true
        }
    );
}

#[test]
fn windows_status_is_read_with_unknown_as_ac() {
    assert_eq!(
        from_windows(0, 0).state(),
        PowerState {
            on_battery: true,
            low_power: false
        }
    );
    assert_eq!(
        from_windows(1, 0).state(),
        PowerState {
            on_battery: false,
            low_power: false
        }
    );
    assert_eq!(from_windows(255, 0).on_battery, None, "unknown line status");
    assert!(!from_windows(255, 0).state().on_battery);
    // Battery saver is bit 0 of the status flag.
    assert_eq!(
        from_windows(0, 1).state(),
        PowerState {
            on_battery: true,
            low_power: true
        }
    );
    assert!(
        !from_windows(1, 0b10).state().low_power,
        "other bits are ignored"
    );
}

#[test]
fn pmset_output_is_read_and_anything_else_is_unknown() {
    let battery = "Now drawing from 'Battery Power'\n -InternalBattery-0 (id=1) 63%; discharging; 3:02 remaining\n";
    let ac =
        "Now drawing from 'AC Power'\n -InternalBattery-0 (id=1) 100%; charged; 0:00 remaining\n";
    let ups = "Now drawing from 'UPS Power'\n";
    let desktop = "Now drawing from 'AC Power'\n";
    assert_eq!(from_pmset(battery), Some(true));
    assert_eq!(from_pmset(ac), Some(false));
    assert_eq!(
        from_pmset(ups),
        Some(false),
        "a UPS is not the computer's battery"
    );
    assert_eq!(
        from_pmset(desktop),
        Some(false),
        "desktops without a battery are unaffected"
    );
    assert_eq!(from_pmset(""), None);
    assert_eq!(from_pmset("pmset: command not found"), None);
    assert_eq!(from_pmset("Now drawing from 'Solar Power'"), None);
}

#[test]
fn only_the_power_saver_profile_is_low_power() {
    assert!(from_profile("power-saver"));
    assert!(from_profile("power-saver\n"));
    assert!(!from_profile("balanced"));
    assert!(!from_profile("performance"));
    assert!(!from_profile(""));
}

#[test]
fn reading_the_os_never_fails_and_never_hangs() {
    // Whatever this machine (or CI container) has, the call returns a state.
    let state = block_on(read());
    let _ = (state.on_battery, state.low_power);
}

#[test]
fn polling_is_at_least_as_often_as_the_shortest_metrics_interval() {
    assert!(
        POLL_EVERY <= Duration::from_secs(10),
        "resume within one interval (FR-024a)"
    );
}
