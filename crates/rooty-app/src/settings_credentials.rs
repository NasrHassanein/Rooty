//! The "Saved credentials" settings page (FR-017f, FR-038): each saved entry by host and
//! type (password, or passphrase with the key file name), never the secret; entries whose
//! host left the config are marked; when the system keychain cannot be used, the page says
//! why (and no save offer appears after logins).

use rooty_ssh::keyring::{Account, Listed, StoreError};

use crate::i18n::I18n;

/// One entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialRow {
    /// The entry (for Remove).
    pub account: Account,
    /// Host alias.
    pub host: String,
    /// "password", or "passphrase (`id_ed25519`)".
    pub what: String,
    /// The host is no longer in the SSH config.
    pub orphaned: bool,
}

/// The page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialsPage {
    /// Entries by host, passwords first.
    pub rows: Vec<CredentialRow>,
    /// Why the keychain cannot be used, if it cannot.
    pub unavailable: Option<String>,
}

/// What an entry is, in words.
#[must_use]
pub fn what(account: &Account, i18n: &I18n) -> String {
    match account.key_file_name() {
        None => i18n.tr("save-secret-kind-password", &[]),
        Some(key) => format!("{} ({key})", i18n.tr("save-secret-kind-passphrase", &[])),
    }
}

/// The explanation for a keychain that cannot be used.
#[must_use]
pub fn store_problem(e: &StoreError, i18n: &I18n) -> String {
    match e {
        StoreError::Unavailable(reason) => {
            i18n.tr_text("credentials-unavailable", &[("reason", reason.clone())])
        }
        StoreError::Locked => i18n.tr("credentials-locked", &[]),
    }
}

/// Builds the page from the index and the keychain's state.
#[must_use]
pub fn page(
    mut listed: Vec<Listed>,
    status: &Result<(), StoreError>,
    i18n: &I18n,
) -> CredentialsPage {
    listed.sort_by(|a, b| {
        (
            a.account.host(),
            a.account.key_file_name().is_some(),
            &a.account,
        )
            .cmp(&(
                b.account.host(),
                b.account.key_file_name().is_some(),
                &b.account,
            ))
    });
    CredentialsPage {
        rows: listed
            .into_iter()
            .map(|l| CredentialRow {
                host: l.account.host().to_owned(),
                what: what(&l.account, i18n),
                orphaned: l.orphaned,
                account: l.account,
            })
            .collect(),
        unavailable: status.as_ref().err().map(|e| store_problem(e, i18n)),
    }
}
