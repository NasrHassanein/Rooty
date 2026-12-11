//! Shared test helpers (not a test target of its own).
#![allow(dead_code, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use rooty_inventory::Inventory;
use rooty_sshconfig::ConfigSet;
use rooty_sshconfig::include::LoadOptions;

/// The config fixtures folder.
pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/configs")
}

/// Inventory of `reference.conf`.
pub fn reference() -> Inventory {
    let f = fixtures();
    Inventory::from_config(&ConfigSet::load(&LoadOptions {
        root: f.join("reference.conf"),
        ssh_dir: f.clone(),
        home: f,
    }))
}

/// An inventory from config text.
pub fn from_text(text: &str) -> Inventory {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config"), text).unwrap();
    let set = ConfigSet::load(&LoadOptions {
        root: dir.path().join("config"),
        ssh_dir: dir.path().to_owned(),
        home: dir.path().to_owned(),
    });
    Inventory::from_config(&set)
}
