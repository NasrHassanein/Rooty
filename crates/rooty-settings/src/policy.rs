//! Administrator policy (FR-028b; contracts/settings-schema.md §Administrator policy file).
//!
//! | OS | Location |
//! |----|----------|
//! | Linux | `/etc/rooty/policy.toml` |
//! | macOS | `/Library/Application Support/Rooty/policy.toml` |
//! | Windows | `HKLM\Software\Policies\Rooty`, DWORD `UpdatesDisabled` |
//!
//! A policy file that exists but cannot be understood turns updates off: an administrator
//! who wrote one meant to restrict Rooty.

use std::path::Path;

use crate::paths::{InstallKind, Os};

/// Linux policy file.
pub const LINUX_POLICY_PATH: &str = "/etc/rooty/policy.toml";
/// macOS policy file.
pub const MACOS_POLICY_PATH: &str = "/Library/Application Support/Rooty/policy.toml";
/// Windows policy key, below `HKEY_LOCAL_MACHINE`.
pub const WINDOWS_POLICY_KEY: &str = r"HKLM\Software\Policies\Rooty";

/// Settings an administrator has locked (data-model.md `AdminPolicy.updates_disabled`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdminPolicy {
    /// Updates are off and the setting is locked.
    pub updates_disabled: bool,
}

impl AdminPolicy {
    /// Reads the policy for this OS. No policy means nothing is locked.
    #[must_use]
    pub fn current() -> Self {
        match Os::current() {
            Os::Linux => Self::from_file(Path::new(LINUX_POLICY_PATH)),
            Os::MacOs => Self::from_file(Path::new(MACOS_POLICY_PATH)),
            Os::Windows => Self::from_registry(),
        }
    }

    /// Reads a policy file: missing → nothing locked; unreadable or invalid → updates off.
    #[must_use]
    pub fn from_file(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_toml(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(_) => Self {
                updates_disabled: true,
            },
        }
    }

    /// Parses policy TOML. Invalid TOML or a non-boolean `updates_disabled` → updates off.
    #[must_use]
    pub fn from_toml(text: &str) -> Self {
        let Ok(table) = text.parse::<toml::Table>() else {
            return Self {
                updates_disabled: true,
            };
        };
        let updates_disabled = match table.get("updates_disabled") {
            None => false,
            Some(toml::Value::Boolean(b)) => *b,
            Some(_) => true,
        };
        Self { updates_disabled }
    }

    /// Parses the output of `reg query <key> /v UpdatesDisabled`. Any non-zero DWORD locks
    /// updates off.
    #[must_use]
    pub fn from_reg_query(output: &str) -> Self {
        let updates_disabled = output.lines().any(|line| {
            let mut parts = line.split_whitespace();
            parts
                .next()
                .is_some_and(|n| n.eq_ignore_ascii_case("UpdatesDisabled"))
                && parts
                    .next()
                    .is_some_and(|t| t.eq_ignore_ascii_case("REG_DWORD"))
                && parts.next().is_some_and(|v| {
                    let v = v.trim_start_matches("0x").trim_start_matches("0X");
                    u32::from_str_radix(v, 16) != Ok(0)
                })
        });
        Self { updates_disabled }
    }

    /// Reads the Windows policy key with `reg.exe` (no key or value → nothing locked).
    fn from_registry() -> Self {
        let output = std::process::Command::new("reg")
            .args(["query", WINDOWS_POLICY_KEY, "/v", "UpdatesDisabled"])
            .output();
        match output {
            Ok(out) if out.status.success() => {
                Self::from_reg_query(&String::from_utf8_lossy(&out.stdout))
            }
            _ => Self::default(),
        }
    }
}

/// Whether Rooty updates itself, and if not, who decided (FR-028b). Settings show the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatesState {
    /// Rooty checks for and installs updates.
    On,
    /// The user turned updates off in settings.
    OffByUser,
    /// "Managed by your administrator": off and locked.
    ManagedByAdministrator,
    /// Updates come from the Linux package manager.
    FromPackageManager,
    /// Updates come from Flathub.
    FromFlathub,
}

impl UpdatesState {
    /// Precedence: install kind, then administrator policy, then the user's setting.
    #[must_use]
    pub fn resolve(setting_enabled: bool, policy: AdminPolicy, install: InstallKind) -> Self {
        match install {
            InstallKind::PackageManager => Self::FromPackageManager,
            InstallKind::Flatpak => Self::FromFlathub,
            InstallKind::Standalone if policy.updates_disabled => Self::ManagedByAdministrator,
            InstallKind::Standalone if setting_enabled => Self::On,
            InstallKind::Standalone => Self::OffByUser,
        }
    }

    /// Whether an update check may be made (with updates off, none is made).
    #[must_use]
    pub fn checks_for_updates(self) -> bool {
        self == Self::On
    }

    /// Whether the user can change the setting.
    #[must_use]
    pub fn user_can_change(self) -> bool {
        matches!(self, Self::On | Self::OffByUser)
    }
}
