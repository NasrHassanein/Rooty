//! Everything that talks to the installed OpenSSH client: discovery and version check, the
//! shared command builder, host-key decisions, the askpass helper and saved credentials
//! (FR-015–FR-017f).
#![deny(missing_docs)]

pub mod askpass;
pub mod command;
pub mod discover;
pub mod host_keys;
pub mod keyring;
