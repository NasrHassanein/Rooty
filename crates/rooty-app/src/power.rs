//! OS power state for metrics (FR-024a, research R22): whether the computer runs on battery and
//! whether the OS low-power or battery-saver mode is on.
//!
//! Anything that cannot be read counts as "on AC power, not low-power", so a desktop, a locked
//! down system or a missing service never slows or pauses metrics. The reading is cheap; the
//! app polls it every [`POLL_EVERY`], which is no longer than the shortest metrics interval, so
//! normal collection resumes within one interval after the computer is plugged in.

use std::time::Duration;

pub use rooty_metrics::scheduler::PowerState;

/// How often the app reads the power state.
pub const POLL_EVERY: Duration = Duration::from_secs(10);

/// What a platform probe found; `None` = could not tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Reading {
    /// Running on battery.
    pub on_battery: Option<bool>,
    /// Low-power or battery-saver mode is on.
    pub low_power: Option<bool>,
}

impl Reading {
    /// Unknown values fall back to AC power and no low-power mode.
    #[must_use]
    pub fn state(self) -> PowerState {
        PowerState {
            on_battery: self.on_battery.unwrap_or(false),
            low_power: self.low_power.unwrap_or(false),
        }
    }
}

/// Windows `SYSTEM_POWER_STATUS`: `ACLineStatus` 0 = offline (battery), 1 = online, 255 =
/// unknown; bit 0 of `SystemStatusFlag` = battery saver on.
#[must_use]
pub fn from_windows(ac_line_status: u8, system_status_flag: u8) -> Reading {
    Reading {
        on_battery: match ac_line_status {
            0 => Some(true),
            1 => Some(false),
            _ => None,
        },
        low_power: Some(system_status_flag & 1 == 1),
    }
}

/// macOS `pmset -g batt`: the first line says `Now drawing from 'Battery Power'` or
/// `'AC Power'` (or `'UPS Power'`, which is not a battery in the computer).
#[must_use]
pub fn from_pmset(output: &str) -> Option<bool> {
    let line = output.lines().find(|l| l.contains("Now drawing from"))?;
    if line.contains("'Battery Power'") {
        Some(true)
    } else if line.contains("'AC Power'") || line.contains("'UPS Power'") {
        Some(false)
    } else {
        None
    }
}

/// power-profiles-daemon's `ActiveProfile`: `power-saver` is the OS low-power mode.
#[must_use]
pub fn from_profile(active_profile: &str) -> bool {
    active_profile.trim() == "power-saver"
}

/// Reads the power state. Never fails: see the module docs for the fallback.
pub async fn read() -> PowerState {
    imp::read().await.state()
}

#[cfg(target_os = "linux")]
mod imp {
    use zbus::{Connection, OwnedVariant, Variant};

    use super::{Reading, from_profile};

    async fn property(
        conn: &Connection,
        dest: &str,
        path: &str,
        iface: &str,
        name: &str,
    ) -> Option<OwnedVariant> {
        let reply = conn
            .call_method(
                Some(dest),
                path,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(iface, name),
            )
            .await
            .ok()?;
        reply.body().deserialize::<OwnedVariant>().ok()
    }

    pub async fn read() -> Reading {
        let Ok(conn) = Connection::system().await else {
            return Reading::default();
        };
        // `Get` replies with a variant that may itself be wrapped once more.
        let on_battery = property(
            &conn,
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower",
            "org.freedesktop.UPower",
            "OnBattery",
        )
        .await
        .and_then(|v| match &*v {
            Variant::Bool(b) => Some(*b),
            Variant::Variant(inner) => match &**inner {
                Variant::Bool(b) => Some(*b),
                _ => None,
            },
            _ => None,
        });
        let low_power = property(
            &conn,
            "net.hadess.PowerProfiles",
            "/net/hadess/PowerProfiles",
            "net.hadess.PowerProfiles",
            "ActiveProfile",
        )
        .await
        .and_then(|v| match &*v {
            Variant::Str(s) => Some(from_profile(s)),
            Variant::Variant(inner) => match &**inner {
                Variant::Str(s) => Some(from_profile(s)),
                _ => None,
            },
            _ => None,
        });
        Reading {
            on_battery,
            low_power,
        }
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use objc2_foundation::NSProcessInfo;

    use super::{Reading, from_pmset};

    #[allow(clippy::unused_async)] // the same signature on every platform
    pub async fn read() -> Reading {
        let low_power = Some(NSProcessInfo::processInfo().isLowPowerModeEnabled());
        let on_battery = std::process::Command::new("pmset")
            .args(["-g", "batt"])
            .output()
            .ok()
            .and_then(|o| from_pmset(&String::from_utf8_lossy(&o.stdout)));
        Reading {
            on_battery,
            low_power,
        }
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod imp {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

    use super::{Reading, from_windows};

    #[allow(clippy::unused_async)] // the same signature on every platform
    pub async fn read() -> Reading {
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: `status` is a valid, writable SYSTEM_POWER_STATUS for the call's duration.
        if unsafe { GetSystemPowerStatus(&raw mut status) }.is_err() {
            return Reading::default();
        }
        from_windows(status.ACLineStatus, status.SystemStatusFlag)
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod imp {
    use super::Reading;

    #[allow(clippy::unused_async)] // the same signature on every platform
    pub async fn read() -> Reading {
        Reading::default()
    }
}
