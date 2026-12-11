//! What a launch does before any window opens (plan: askpass dispatch → update guard →
//! single instance → UI).

use std::ffi::OsString;

use crate::launch::{Launch, parse_args};

/// Environment variable that marks an askpass-helper launch (contracts/askpass-helper.md).
pub const ASKPASS_TOKEN_VAR: &str = rooty_ssh::askpass::TOKEN_ENV;

/// How this process runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Started by `ssh` as `SSH_ASKPASS`: answer one prompt, never start the UI.
    Askpass,
    /// Normal start, with the launch request (FR-033a).
    App(Launch),
}

/// Decides the mode from the environment and the arguments (without the program name).
/// See [`parse_args`] for the arguments.
#[must_use]
pub fn mode(env: impl Fn(&str) -> Option<OsString>, args: &[String]) -> Mode {
    if env(ASKPASS_TOKEN_VAR).is_some_and(|v| !v.is_empty()) {
        return Mode::Askpass;
    }
    Mode::App(parse_args(args))
}

/// The user name used for the per-user pipe name on Windows.
#[must_use]
pub fn user_name(env: impl Fn(&str) -> Option<OsString>) -> String {
    ["USER", "USERNAME", "LOGNAME"]
        .iter()
        .find_map(|k| env(k).filter(|v| !v.is_empty()))
        .map_or_else(|| "user".to_owned(), |v| v.to_string_lossy().into_owned())
}
