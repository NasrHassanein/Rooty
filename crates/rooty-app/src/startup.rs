//! What a launch does before any window opens (plan: askpass dispatch → update guard →
//! single instance → UI).

use std::ffi::OsString;

use crate::single_instance::{Request, Source};

/// Environment variable that marks an askpass-helper launch (contracts/askpass-helper.md).
pub const ASKPASS_TOKEN_VAR: &str = "ROOTY_ASKPASS_TOKEN";

/// How this process runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Started by `ssh` as `SSH_ASKPASS`: answer one prompt, never start the UI.
    Askpass,
    /// Normal start.
    App(Request),
}

/// Decides the mode from the environment and the arguments (without the program name).
/// Arguments that are not options are host aliases to open.
#[must_use]
pub fn mode(env: impl Fn(&str) -> Option<OsString>, args: &[String]) -> Mode {
    if env(ASKPASS_TOKEN_VAR).is_some_and(|v| !v.is_empty()) {
        return Mode::Askpass;
    }
    let hosts: Vec<String> = args
        .iter()
        .filter(|a| !a.starts_with('-'))
        .cloned()
        .collect();
    let source = if hosts.is_empty() {
        Source::None
    } else {
        Source::Cli
    };
    Mode::App(Request::activate(source, hosts))
}

/// The user name used for the per-user pipe name on Windows.
#[must_use]
pub fn user_name(env: impl Fn(&str) -> Option<OsString>) -> String {
    ["USER", "USERNAME", "LOGNAME"]
        .iter()
        .find_map(|k| env(k).filter(|v| !v.is_empty()))
        .map_or_else(|| "user".to_owned(), |v| v.to_string_lossy().into_owned())
}
