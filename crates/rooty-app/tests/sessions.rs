//! Session services: only with a usable `ssh`; saved secrets go to the store and only their
//! names to the index file, which survives a restart (FR-017f).
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rooty_app::sessions::{Services, ServicesSetup, askpass_dir, index_file, load_index};
use rooty_ssh::command::Sandbox;
use rooty_ssh::discover::Discovery;
use rooty_ssh::keyring::{Account, SecretStore, StoreError};

#[derive(Default)]
struct Memory(Mutex<HashMap<String, String>>);

impl SecretStore for Memory {
    fn get(&self, account: &Account) -> Result<Option<rooty_ssh::keyring::Secret>, StoreError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .get(&account.name())
            .cloned()
            .map(Into::into))
    }
    fn set(&self, account: &Account, secret: &str) -> Result<(), StoreError> {
        self.0.lock().unwrap().insert(account.name(), secret.into());
        Ok(())
    }
    fn delete(&self, account: &Account) -> Result<(), StoreError> {
        self.0.lock().unwrap().remove(&account.name());
        Ok(())
    }
    fn status(&self) -> Result<(), StoreError> {
        Ok(())
    }
}

fn setup(state: &Path, discovery: Discovery) -> ServicesSetup {
    ServicesSetup {
        discovery,
        sandbox: Sandbox::None,
        config_file: PathBuf::from("/home/u/.ssh/config"),
        default_config: PathBuf::from("/home/u/.ssh/config"),
        state_dir: state.to_owned(),
        data_dir: state.to_owned(),
        runtime_dir: None,
        display_set: true,
    }
}

fn ready() -> Discovery {
    Discovery::Ready {
        program: "/usr/bin/ssh".into(),
        version: (9, 6),
    }
}

#[test]
fn no_usable_ssh_means_no_sessions() {
    let d = tempfile::tempdir().unwrap();
    let store: Arc<dyn SecretStore + Send + Sync> = Arc::new(Memory::default());
    assert!(Services::new(setup(d.path(), Discovery::NotFound), Arc::clone(&store)).is_none());
    assert!(Services::new(setup(d.path(), ready()), store).is_some());
}

#[test]
fn saved_secrets_are_indexed_by_name_only() {
    let d = tempfile::tempdir().unwrap();
    let memory = Arc::new(Memory::default());
    let store: Arc<dyn SecretStore + Send + Sync> = memory.clone();
    let (s, _questions) = Services::new(setup(d.path(), ready()), store).unwrap();
    let web = Account::Password {
        host: "web1".into(),
    };
    s.save_secret(web.clone(), "hunter2").unwrap();
    s.save_secret(
        Account::Password {
            host: "gone".into(),
        },
        "x",
    )
    .unwrap();
    let text = std::fs::read_to_string(index_file(d.path())).unwrap();
    assert!(
        text.contains("web1:password") && !text.contains("hunter2"),
        "{text}"
    );
    let listed = s.saved(&|h| h == "web1");
    assert_eq!(listed.iter().filter(|l| l.orphaned).count(), 1);
    assert_eq!(
        load_index(&index_file(d.path())).list(&|_| true).len(),
        2,
        "survives restart"
    );
    s.remove_secret(&web).unwrap();
    assert_eq!(memory.0.lock().unwrap().len(), 1);
    s.remove_all_secrets().unwrap();
    assert!(memory.0.lock().unwrap().is_empty());
    assert_eq!(load_index(&index_file(d.path())).list(&|_| true), vec![]);
}

#[test]
fn askpass_sockets_prefer_the_runtime_folder() {
    let state = Path::new("/home/u/.local/state/rooty");
    let run = Path::new("/run/user/1000");
    if cfg!(unix) {
        assert_eq!(askpass_dir(state, Some(run)), run.join("rooty"));
    }
    assert_eq!(askpass_dir(state, None), state.join("askpass"));
    assert_eq!(
        askpass_dir(state, Some(Path::new("relative"))),
        state.join("askpass")
    );
}
