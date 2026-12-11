//! T021: administrator policy and "managed by your administrator" precedence (FR-028b).
#![allow(clippy::unwrap_used)]

use std::fs;

use rooty_settings::{AdminPolicy, InstallKind, UpdatesState};

#[test]
fn policy_file_rules() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("policy.toml");
    assert!(
        !AdminPolicy::from_file(&path).updates_disabled,
        "missing = nothing locked"
    );
    fs::write(&path, "updates_disabled = true\n").unwrap();
    assert!(AdminPolicy::from_file(&path).updates_disabled);
    fs::write(&path, "updates_disabled = false\n").unwrap();
    assert!(!AdminPolicy::from_file(&path).updates_disabled);
    fs::write(&path, "# no keys\n").unwrap();
    assert!(!AdminPolicy::from_file(&path).updates_disabled);
    fs::write(&path, "updates_disabled = = oops").unwrap();
    assert!(
        AdminPolicy::from_file(&path).updates_disabled,
        "invalid file turns updates off"
    );
    fs::write(&path, "updates_disabled = \"yes\"").unwrap();
    assert!(AdminPolicy::from_file(&path).updates_disabled);
}

#[test]
fn windows_registry_value() {
    let on = "\r\nHKEY_LOCAL_MACHINE\\Software\\Policies\\Rooty\r\n    UpdatesDisabled    REG_DWORD    0x1\r\n";
    let off = "\r\nHKEY_LOCAL_MACHINE\\Software\\Policies\\Rooty\r\n    UpdatesDisabled    REG_DWORD    0x0\r\n";
    assert!(AdminPolicy::from_reg_query(on).updates_disabled);
    assert!(!AdminPolicy::from_reg_query(off).updates_disabled);
    assert!(!AdminPolicy::from_reg_query("").updates_disabled);
    let text = "    UpdatesDisabled    REG_SZ    1\r\n";
    assert!(
        !AdminPolicy::from_reg_query(text).updates_disabled,
        "only DWORD counts"
    );
}

#[test]
fn precedence_install_kind_then_admin_then_user() {
    use InstallKind::{Flatpak, PackageManager, Standalone};
    use UpdatesState::{FromFlathub, FromPackageManager, ManagedByAdministrator, OffByUser, On};

    let locked = AdminPolicy {
        updates_disabled: true,
    };
    let free = AdminPolicy::default();
    assert_eq!(UpdatesState::resolve(true, free, Standalone), On);
    assert_eq!(UpdatesState::resolve(false, free, Standalone), OffByUser);
    assert_eq!(
        UpdatesState::resolve(true, locked, Standalone),
        ManagedByAdministrator
    );
    assert_eq!(
        UpdatesState::resolve(true, locked, PackageManager),
        FromPackageManager
    );
    assert_eq!(UpdatesState::resolve(true, free, Flatpak), FromFlathub);

    assert!(On.checks_for_updates());
    for s in [
        OffByUser,
        ManagedByAdministrator,
        FromPackageManager,
        FromFlathub,
    ] {
        assert!(!s.checks_for_updates(), "{s:?}: no check when off");
    }
    assert!(OffByUser.user_can_change());
    assert!(!ManagedByAdministrator.user_can_change());
}

#[test]
fn reading_this_machines_policy_does_not_fail() {
    let _ = AdminPolicy::current();
}
