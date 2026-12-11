//! Saved credentials page model (FR-017f, FR-038).
#![allow(clippy::unwrap_used)]

use rooty_app::i18n::I18n;
use rooty_app::settings_credentials::page;
use rooty_ssh::keyring::{Account, Listed, StoreError};

fn listed() -> Vec<Listed> {
    vec![
        Listed {
            account: Account::Passphrase {
                host: "web1".into(),
                key_file: "/home/u/.ssh/id_ed25519".into(),
            },
            orphaned: false,
        },
        Listed {
            account: Account::Password { host: "old".into() },
            orphaned: true,
        },
        Listed {
            account: Account::Password {
                host: "web1".into(),
            },
            orphaned: false,
        },
    ]
}

#[test]
fn entries_by_host_with_type_and_orphan_mark_never_the_secret() {
    let i = I18n::new(Some("en-US")).unwrap();
    let p = page(listed(), &Ok(()), &i);
    let shown: Vec<(&str, &str, bool)> = p
        .rows
        .iter()
        .map(|r| (r.host.as_str(), r.what.as_str(), r.orphaned))
        .collect();
    assert_eq!(
        shown,
        [
            ("old", "password", true),
            ("web1", "password", false),
            ("web1", "passphrase (id_ed25519)", false),
        ]
    );
    assert_eq!(p.unavailable, None);
}

#[test]
fn an_unusable_keychain_is_explained() {
    let i = I18n::new(Some("en-US")).unwrap();
    let p = page(
        vec![],
        &Err(StoreError::Unavailable("no Secret Service".into())),
        &i,
    );
    assert!(p.unavailable.unwrap().contains("no Secret Service"));
    let p = page(vec![], &Err(StoreError::Locked), &i);
    assert!(p.unavailable.unwrap().contains("locked"));
}
