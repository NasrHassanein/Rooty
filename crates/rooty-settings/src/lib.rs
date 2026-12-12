//! Rooty-owned files: per-OS paths, versioned TOML files, settings, admin policy, keymaps,
//! themes, profiles, tab layout and connection history (FR-027, FR-035).
#![deny(missing_docs)]

pub mod columns;
pub mod history;
pub mod keymap;
pub mod orphans;
pub mod paths;
pub mod policy;
pub mod profiles;
pub mod settings;
pub mod tab_layout;
pub mod themes;
pub mod versioned;
pub mod view_state;

pub use paths::{InstallKind, Os, Paths};
pub use policy::{AdminPolicy, UpdatesState};
pub use settings::AppSettings;
pub use versioned::{LoadOutcome, SaveError, Store, VersionedFile};
