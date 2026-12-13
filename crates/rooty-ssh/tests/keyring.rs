//! T077: saved credentials — opt-in save, account format, orphan listing, never deleted
//! automatically, locked or unavailable store is a miss that changes nothing (FR-017,
//! FR-017f, FR-038; data-model.md `SavedCredential`).
#![allow(clippy::unwrap_used)]

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use rooty_ssh::keyring::{Account, Credentials, SERVICE, SecretStore, StoreError, classify_prompt};

#[derive(Default)]
struct Fake {
    secrets: RefCell<BTreeMap<String, String>>,
    locked: Cell<bool>,
    unavailable: Cell<bool>,
    gets: Cell<usize>,
}

impl Fake {
    fn check(&self) -> Result<(), StoreError> {
        if self.unavailable.get() {
            return Err(StoreError::Unavailable("no Secret Service".into()));
        }
        if self.locked.get() {
            return Err(StoreError::Locked);
        }
        Ok(())
    }
}

impl SecretStore for Fake {
    fn get(&self, a: &Account) -> Result<Option<rooty_ssh::keyring::Secret>, StoreError> {
        self.gets.set(self.gets.get() + 1);
        self.check()?;
        Ok(self
            .secrets
            .borrow()
            .get(&a.name())
            .cloned()
            .map(Into::into))
    }
    fn set(&self, a: &Account, s: &str) -> Result<(), StoreError> {
        self.check()?;
        self.secrets.borrow_mut().insert(a.name(), s.into());
        Ok(())
    }
    fn delete(&self, a: &Account) -> Result<(), StoreError> {
        self.check()?;
        self.secrets.borrow_mut().remove(&a.name());
        Ok(())
    }
    fn status(&self) -> Result<(), StoreError> {
        self.check()
    }
}

fn pw(host: &str) -> Account {
    Account::Password { host: host.into() }
}

fn pp(host: &str, key: &str) -> Account {
    Account::Passphrase {
        host: host.into(),
        key_file: key.into(),
    }
}

#[test]
fn account_names_follow_the_data_model() {
    assert_eq!(SERVICE, "dev.rooty.Rooty");
    assert_eq!(pw("web1").name(), "web1:password");
    assert_eq!(
        pp("web1", "/home/u/.ssh/id_ed25519").name(),
        "web1:passphrase:/home/u/.ssh/id_ed25519"
    );
    assert_eq!(
        pp("w", "C:\\Users\\u\\.ssh\\id_rsa").key_file_name(),
        Some("id_rsa")
    );
    for a in [pw("db.stg"), pp("a", "/k:with:colons")] {
        assert_eq!(Account::parse(&a.name()), Some(a));
    }
    assert_eq!(Account::parse("nonsense"), None);
    assert_eq!(Account::parse(":password"), None);
}

#[test]
fn prompts_are_classified() {
    assert_eq!(
        classify_prompt("deploy@web1.example.com's password: ", "web1"),
        Some(pw("web1"))
    );
    assert_eq!(classify_prompt("Password:", "web1"), Some(pw("web1")));
    assert_eq!(
        classify_prompt(
            "Enter passphrase for key '/home/u/.ssh/id_ed25519': ",
            "web1"
        ),
        Some(pp("web1", "/home/u/.ssh/id_ed25519"))
    );
    for other in [
        "Are you sure you want to continue connecting (yes/no/[fingerprint])?",
        "Verification code:",
        "One-time password:",
    ] {
        assert_eq!(classify_prompt(other, "web1"), None, "{other}");
    }
}

#[test]
fn save_list_and_remove() {
    let store = Fake::default();
    let mut c = Credentials::default();
    assert!(!c.has_any("web1"), "nothing is saved without opting in");
    c.save(&store, pw("web1"), "s3cret").unwrap();
    c.save(&store, pp("old", "/k"), "pass").unwrap();
    assert!(c.has_any("web1"));
    assert_eq!(
        c.lookup(&store, &pw("web1")).as_deref().map(String::as_str),
        Some("s3cret")
    );
    let listed = c.list(&|h: &str| h == "web1");
    assert_eq!(listed.len(), 2);
    assert!(
        listed
            .iter()
            .any(|l| l.account == pp("old", "/k") && l.orphaned),
        "listed as orphaned, not deleted"
    );
    let back = Credentials::from_table(&toml::to_string(&c.to_table()).unwrap().parse().unwrap());
    assert_eq!(back, c);
    assert!(
        !toml::to_string(&c.to_table()).unwrap().contains("s3cret"),
        "the index never holds secrets"
    );
    c.remove(&store, &pw("web1")).unwrap();
    assert!(store.secrets.borrow().get("web1:password").is_none());
    c.remove_all(&store).unwrap();
    assert_eq!(c.list(&|_: &str| true).len(), 0);
}

#[test]
fn locked_or_unavailable_stores_are_a_miss_that_changes_nothing() {
    let store = Fake::default();
    let mut c = Credentials::default();
    c.save(&store, pw("web1"), "s3cret").unwrap();
    store.locked.set(true);
    let before = store.gets.get();
    assert_eq!(
        c.lookup(&store, &pw("web1")),
        None,
        "falls back to the prompt"
    );
    assert_eq!(
        store.gets.get() - before,
        1,
        "one unlock attempt per connection attempt"
    );
    assert!(c.remove(&store, &pw("web1")).is_err());
    assert!(c.has_any("web1"), "the entry is not touched");
    store.locked.set(false);
    assert_eq!(
        c.lookup(&store, &pw("web1")).as_deref().map(String::as_str),
        Some("s3cret")
    );
    store.unavailable.set(true);
    assert!(
        matches!(store.status(), Err(StoreError::Unavailable(_))),
        "the save offer is hidden"
    );
    assert!(c.save(&store, pw("db"), "x").is_err());
    assert!(!c.has_any("db"));
}

#[test]
fn unknown_entries_are_not_looked_up() {
    let store = Fake::default();
    store
        .secrets
        .borrow_mut()
        .insert("web1:password".into(), "planted".into());
    let c = Credentials::default();
    assert_eq!(
        c.lookup(&store, &pw("web1")),
        None,
        "only entries Rooty saved are used"
    );
    assert_eq!(store.gets.get(), 0);
}
