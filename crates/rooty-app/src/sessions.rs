//! What every terminal session of this run shares (FR-015a, FR-017f): the `ssh` found at
//! start, the askpass broker with its secret store and the index of saved secrets, and the
//! folder for per-session askpass sockets.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use rooty_settings::versioned::VersionedFile;
use rooty_ssh::askpass::Broker;
use rooty_ssh::command::Sandbox;
use rooty_ssh::discover::Discovery;
use rooty_ssh::keyring::{Account, Credentials, OsStore, SecretStore, StoreError};

use crate::connect::{self, ConnectContext};
use crate::secret_prompt::{ANSWER_TIMEOUT, SecretRequest, UiPrompt};

/// How long after the last secret was typed, with no new prompt, the login counts as
/// accepted and Rooty offers to save the secret.
pub const SAVE_OFFER_AFTER: Duration = Duration::from_secs(2);

/// Schema version of the saved-secrets index file.
const INDEX_VERSION: u32 = 1;

/// Shared session services.
pub struct Services {
    /// How `ssh` is started.
    pub ctx: ConnectContext,
    /// Answers askpass requests.
    pub broker: Arc<Broker>,
    /// Folder of the askpass sockets.
    pub askpass_dir: PathBuf,
    credentials: Arc<Mutex<Credentials>>,
    store: Arc<dyn SecretStore + Send + Sync>,
    index_file: PathBuf,
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Services")
            .field("ctx", &self.ctx)
            .finish_non_exhaustive()
    }
}

/// Where the askpass sockets go: the per-user runtime folder when there is one (Unix
/// socket paths are limited to about 100 bytes), else `<state>/askpass`.
#[must_use]
pub fn askpass_dir(state: &Path, runtime_dir: Option<&Path>) -> PathBuf {
    match runtime_dir {
        Some(r) if cfg!(unix) && r.is_absolute() => r.join("rooty"),
        _ => state.join("askpass"),
    }
}

/// The saved-secrets index file (account names only, never secrets).
#[must_use]
pub fn index_file(state: &Path) -> PathBuf {
    state.join("credentials.toml")
}

/// Reads the index; a missing or unreadable file is an empty index.
#[must_use]
pub fn load_index(path: &Path) -> Credentials {
    let (table, _) = VersionedFile::new(path, INDEX_VERSION).load(SystemTime::now(), |_, _| {});
    Credentials::from_table(&table)
}

/// What [`Services::new`] needs.
#[derive(Debug, Clone)]
pub struct ServicesSetup {
    /// Result of `ssh` discovery; sessions are only possible when ready.
    pub discovery: Discovery,
    /// Native or Flatpak.
    pub sandbox: Sandbox,
    /// The SSH config file in use.
    pub config_file: PathBuf,
    /// `~/.ssh/config`.
    pub default_config: PathBuf,
    /// Rooty's state folder.
    pub state_dir: PathBuf,
    /// Rooty's data folder (Flatpak askpass wrapper).
    pub data_dir: PathBuf,
    /// `XDG_RUNTIME_DIR` or similar.
    pub runtime_dir: Option<PathBuf>,
    /// Whether `DISPLAY` is set.
    pub display_set: bool,
}

impl Services {
    /// The services, and the questions the UI must answer; `None` when no usable `ssh`.
    #[must_use]
    pub fn new(
        setup: ServicesSetup,
        store: Arc<dyn SecretStore + Send + Sync>,
    ) -> Option<(Self, async_channel::Receiver<SecretRequest>)> {
        let Discovery::Ready { program, .. } = setup.discovery else {
            return None;
        };
        let index_file = index_file(&setup.state_dir);
        let credentials = Arc::new(Mutex::new(load_index(&index_file)));
        let (prompt, questions) = UiPrompt::new(ANSWER_TIMEOUT);
        let broker = Arc::new(Broker::new(
            Arc::clone(&credentials),
            Arc::clone(&store),
            Arc::new(prompt),
        ));
        let ctx = ConnectContext {
            askpass_program: connect::askpass_program(&setup.sandbox, &setup.data_dir),
            sandbox: setup.sandbox,
            ssh_program: program,
            config_file: setup.config_file,
            default_config: setup.default_config,
            display_set: setup.display_set,
        };
        let services = Self {
            ctx,
            broker,
            askpass_dir: askpass_dir(&setup.state_dir, setup.runtime_dir.as_deref()),
            credentials,
            store,
            index_file,
        };
        Some((services, questions))
    }

    /// The OS store.
    #[must_use]
    pub fn os_store() -> Arc<dyn SecretStore + Send + Sync> {
        Arc::new(OsStore)
    }

    fn index(&self) -> MutexGuard<'_, Credentials> {
        self.credentials
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn write_index(&self, creds: &Credentials) {
        if let Err(e) = VersionedFile::new(&self.index_file, INDEX_VERSION).save(&creds.to_table())
        {
            tracing::warn!(error = ?e, "saved-secrets index not written");
        }
    }

    /// Saves a secret in the OS store and records it in the index.
    ///
    /// # Errors
    /// The store refused.
    pub fn save_secret(&self, account: Account, secret: &str) -> Result<(), StoreError> {
        let mut creds = self.index();
        creds.save(&*self.store, account, secret)?;
        self.write_index(&creds);
        Ok(())
    }

    /// Removes one saved secret.
    ///
    /// # Errors
    /// The store refused.
    pub fn remove_secret(&self, account: &Account) -> Result<(), StoreError> {
        let mut creds = self.index();
        creds.remove(&*self.store, account)?;
        self.write_index(&creds);
        Ok(())
    }

    /// Removes every saved secret.
    ///
    /// # Errors
    /// The store refused one; the ones before it are removed.
    pub fn remove_all_secrets(&self) -> Result<(), StoreError> {
        let mut creds = self.index();
        let result = creds.remove_all(&*self.store);
        self.write_index(&creds);
        result
    }

    /// The saved accounts, orphaned ones marked.
    #[must_use]
    pub fn saved(&self, in_config: &dyn Fn(&str) -> bool) -> Vec<rooty_ssh::keyring::Listed> {
        self.index().list(in_config)
    }

    /// Whether the store can be used (for the credentials page).
    ///
    /// # Errors
    /// Why not.
    pub fn store_status(&self) -> Result<(), StoreError> {
        self.store.status()
    }
}
