//! Saved passwords and passphrases (FR-017, FR-017f, FR-038; data-model.md
//! `SavedCredential.service`, `SavedCredential.account`). Secrets live only in the OS
//! credential store, under service [`SERVICE`] and an account naming the host and the kind of
//! secret. OS stores cannot list entries portably, so Rooty keeps an index of the account
//! names it saved (aliases and key-file paths only, never secrets) for the settings page.
//! Entries are never deleted automatically; aliases gone from the config are listed as
//! orphaned.

use std::collections::BTreeSet;

/// Credential-store service name.
pub const SERVICE: &str = "dev.rooty.Rooty";

/// What a saved secret is for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Account {
    /// The login password of a host.
    Password {
        /// Host alias.
        host: String,
    },
    /// The passphrase of a key file used for a host.
    Passphrase {
        /// Host alias.
        host: String,
        /// Identity file path as `ssh` named it.
        key_file: String,
    },
}

impl Account {
    /// The store account: `<host>:password` or `<host>:passphrase:<key file>`.
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Password { host } => format!("{host}:password"),
            Self::Passphrase { host, key_file } => format!("{host}:passphrase:{key_file}"),
        }
    }

    /// Parses a store account. Aliases contain no `:`-separated kind words, so the first
    /// `:password` / `:passphrase:` after the alias decides.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        if let Some(host) = name
            .strip_suffix(":password")
            .filter(|h| !h.is_empty() && !h.contains(':'))
        {
            return Some(Self::Password {
                host: host.to_owned(),
            });
        }
        let (host, key_file) = name.split_once(":passphrase:")?;
        (!host.is_empty() && !host.contains(':') && !key_file.is_empty()).then(|| {
            Self::Passphrase {
                host: host.to_owned(),
                key_file: key_file.to_owned(),
            }
        })
    }

    /// The host alias.
    #[must_use]
    pub fn host(&self) -> &str {
        match self {
            Self::Password { host } | Self::Passphrase { host, .. } => host,
        }
    }

    /// The key file name shown on the settings page (not the whole path), if any.
    #[must_use]
    pub fn key_file_name(&self) -> Option<&str> {
        match self {
            Self::Password { .. } => None,
            Self::Passphrase { key_file, .. } => {
                Some(key_file.rsplit(['/', '\\']).next().unwrap_or(key_file))
            }
        }
    }
}

/// What `ssh` asked for, from its prompt text.
#[must_use]
pub fn classify_prompt(prompt: &str, host: &str) -> Option<Account> {
    let p = prompt.trim();
    if let Some(rest) = p.strip_prefix("Enter passphrase for key '") {
        let key_file = rest
            .split_once("':")
            .map(|(k, _)| k)
            .or_else(|| rest.strip_suffix('\''))?;
        return Some(Account::Passphrase {
            host: host.to_owned(),
            key_file: key_file.to_owned(),
        });
    }
    let lower = p.to_lowercase();
    // "user@host's password:" or "Password:" (keyboard-interactive). Anything else (host-key
    // confirmation, one-time codes) is not ours.
    (lower.ends_with("password:") && !lower.contains("one-time") && !lower.contains("verification"))
        .then(|| Account::Password {
            host: host.to_owned(),
        })
}

/// Why the store could not be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// No credential store on this system (explained on the settings page).
    Unavailable(String),
    /// Locked, and unlocking was cancelled or failed.
    Locked,
}

/// A secret held in memory: overwritten with zeros when dropped (security checklist CHK006).
pub type Secret = zeroize::Zeroizing<String>;

/// A credential store (the OS one, or a fake in tests).
pub trait SecretStore {
    /// The saved secret, `None` if there is none.
    ///
    /// # Errors
    /// The store is unavailable or locked.
    fn get(&self, account: &Account) -> Result<Option<Secret>, StoreError>;
    /// Saves a secret.
    ///
    /// # Errors
    /// The store is unavailable or locked.
    fn set(&self, account: &Account, secret: &str) -> Result<(), StoreError>;
    /// Removes a secret (no error if there was none).
    ///
    /// # Errors
    /// The store is unavailable or locked.
    fn delete(&self, account: &Account) -> Result<(), StoreError>;
    /// Whether the store can be used at all.
    ///
    /// # Errors
    /// Why not.
    fn status(&self) -> Result<(), StoreError>;
}

/// The OS store: macOS Keychain, Windows Credential Manager, Secret Service on Linux.
#[derive(Debug, Clone, Copy, Default)]
pub struct OsStore;

fn map_error(e: &keyring::Error) -> StoreError {
    match e {
        keyring::Error::NoStorageAccess(_) => StoreError::Locked,
        other => StoreError::Unavailable(other.to_string()),
    }
}

impl OsStore {
    fn entry(account: &Account) -> Result<keyring::Entry, StoreError> {
        keyring::Entry::new(SERVICE, &account.name()).map_err(|e| map_error(&e))
    }
}

impl SecretStore for OsStore {
    fn get(&self, account: &Account) -> Result<Option<Secret>, StoreError> {
        match Self::entry(account)?.get_password() {
            Ok(s) => Ok(Some(Secret::new(s))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_error(&e)),
        }
    }

    fn set(&self, account: &Account, secret: &str) -> Result<(), StoreError> {
        Self::entry(account)?
            .set_password(secret)
            .map_err(|e| map_error(&e))
    }

    fn delete(&self, account: &Account) -> Result<(), StoreError> {
        match Self::entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(map_error(&e)),
        }
    }

    fn status(&self) -> Result<(), StoreError> {
        keyring::Entry::store_status()
            .as_ref()
            .copied()
            .map_err(map_error)
    }
}

/// One line on the "Saved credentials" page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// The entry.
    pub account: Account,
    /// The alias is no longer in the config (never removed automatically, FR-038).
    pub orphaned: bool,
}

/// The index of saved entries plus the store they live in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Credentials {
    saved: BTreeSet<Account>,
}

impl Credentials {
    /// Reads the index (`accounts = ["web1:password", …]`); unknown names are skipped.
    #[must_use]
    pub fn from_table(table: &toml::Table) -> Self {
        let saved = table
            .get("accounts")
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(toml::Value::as_str)
            .filter_map(Account::parse)
            .collect();
        Self { saved }
    }

    /// The index to save.
    #[must_use]
    pub fn to_table(&self) -> toml::Table {
        let mut t = toml::Table::new();
        t.insert(
            "accounts".into(),
            self.saved
                .iter()
                .map(|a| toml::Value::from(a.name()))
                .collect::<Vec<_>>()
                .into(),
        );
        t
    }

    /// Entries for the settings page, sorted by host; orphaned ones are marked.
    #[must_use]
    pub fn list(&self, in_config: &dyn Fn(&str) -> bool) -> Vec<Listed> {
        self.saved
            .iter()
            .map(|a| Listed {
                account: a.clone(),
                orphaned: !in_config(a.host()),
            })
            .collect()
    }

    /// Whether anything is saved for a host (host details).
    #[must_use]
    pub fn has_any(&self, host: &str) -> bool {
        self.saved.iter().any(|a| a.host() == host)
    }

    /// Saves a secret after a successful connection, when the user said yes.
    ///
    /// # Errors
    /// The store failed; nothing is recorded.
    pub fn save(
        &mut self,
        store: &dyn SecretStore,
        account: Account,
        secret: &str,
    ) -> Result<(), StoreError> {
        store.set(&account, secret)?;
        self.saved.insert(account);
        Ok(())
    }

    /// The saved secret for an askpass prompt. Any failure (locked, cancelled unlock,
    /// unavailable) is a miss: the user is prompted and the entry is left unchanged.
    #[must_use]
    pub fn lookup(&self, store: &dyn SecretStore, account: &Account) -> Option<Secret> {
        if !self.saved.contains(account) {
            return None;
        }
        store.get(account).ok().flatten()
    }

    /// Removes one entry ("Remove").
    ///
    /// # Errors
    /// The store failed; the entry stays listed.
    pub fn remove(&mut self, store: &dyn SecretStore, account: &Account) -> Result<(), StoreError> {
        store.delete(account)?;
        self.saved.remove(account);
        Ok(())
    }

    /// Removes every entry ("Remove all"); stops at the first failure and returns it, with
    /// the entries not yet removed still listed.
    ///
    /// # Errors
    /// The store failed.
    pub fn remove_all(&mut self, store: &dyn SecretStore) -> Result<(), StoreError> {
        for account in self.saved.clone() {
            self.remove(store, &account)?;
        }
        Ok(())
    }
}
