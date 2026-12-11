//! Where Rooty keeps its files on each OS, including inside the Flatpak sandbox
//! (research R11, R29).
//!
//! | OS | config | state | data | logs |
//! |----|--------|-------|------|------|
//! | Linux | `$XDG_CONFIG_HOME/rooty` | `$XDG_STATE_HOME/rooty` | `$XDG_DATA_HOME/rooty` | state`/logs` |
//! | Flatpak | `~/.var/app/dev.rooty.Rooty/config/rooty` | `…/.local/state/rooty` | `…/data/rooty` | state`/logs` |
//! | macOS | `~/Library/Application Support/dev.rooty.Rooty` | config`/state` | config | `~/Library/Logs/Rooty` |
//! | Windows | `%APPDATA%\rooty\Rooty\config` | `%LOCALAPPDATA%\rooty\Rooty\state` | `…\data` | `…\logs` |
//!
//! Sockets go in a short runtime folder: `$XDG_RUNTIME_DIR/rooty` on Linux (Flatpak:
//! `$XDG_RUNTIME_DIR/app/dev.rooty.Rooty`, shared with the host), `$TMPDIR/rooty-<user>` on
//! macOS, and `/tmp/rooty-<user>` when `XDG_RUNTIME_DIR` is missing.
//!
//! Resolution is a pure function of the OS, environment and home folder ([`Paths::resolve`]),
//! so every platform's rules are tested on every platform.

use std::path::{Path, PathBuf};

/// The Flatpak application ID (research R29).
pub const FLATPAK_APP_ID: &str = "dev.rooty.Rooty";

/// Desktop operating systems Rooty supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    /// Linux (and other XDG systems).
    Linux,
    /// macOS.
    MacOs,
    /// Windows.
    Windows,
}

impl Os {
    /// The OS this binary was built for.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(windows) {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

/// How this copy of Rooty was installed; decides who delivers updates (FR-028b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// Rooty's own installer, archive or `AppImage`: Rooty updates itself.
    Standalone,
    /// A Linux package manager (deb/rpm repository).
    PackageManager,
    /// Flathub (or another Flatpak remote).
    Flatpak,
}

/// Rooty's per-user folders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// Settings, keymap and imported themes.
    pub config: PathBuf,
    /// Tab layout, connection history, single-instance files.
    pub state: PathBuf,
    /// Updater state and other data the user never edits.
    pub data: PathBuf,
    /// Log files.
    pub logs: PathBuf,
    /// The user's SSH folder (`~/.ssh`); also inside Flatpak, where it is shared with the host.
    pub ssh: PathBuf,
    /// Short per-user folder for local sockets (Unix socket paths are limited to 104–108
    /// bytes, ADR 0004). Unused on Windows, which uses named pipes.
    pub runtime: PathBuf,
}

impl Paths {
    /// Folders for this process, from the real environment.
    ///
    /// Returns `None` only if the home folder cannot be found.
    #[must_use]
    pub fn current() -> Option<Self> {
        let home = std::env::home_dir()?;
        let flatpak = in_flatpak();
        Some(Self::resolve(Os::current(), flatpak, &home, |k| {
            std::env::var(k).ok()
        }))
    }

    /// Folders for `os`, given the home folder and an environment lookup. `flatpak` is
    /// whether the process runs inside the Flatpak sandbox (Linux only).
    #[must_use]
    pub fn resolve(
        os: Os,
        flatpak: bool,
        home: &Path,
        env: impl Fn(&str) -> Option<String>,
    ) -> Self {
        // XDG and Windows folder variables must be absolute to be used.
        let abs = |key: &str| env(key).map(PathBuf::from).filter(|p| p.is_absolute());
        let ssh = home.join(".ssh");
        match os {
            Os::Linux => {
                let base = |key: &str, fallback: &str| {
                    abs(key).unwrap_or_else(|| {
                        if flatpak {
                            home.join(".var/app")
                                .join(FLATPAK_APP_ID)
                                .join(fallback_flatpak(key))
                        } else {
                            home.join(fallback)
                        }
                    })
                };
                let state = base("XDG_STATE_HOME", ".local/state").join("rooty");
                let runtime = match abs("XDG_RUNTIME_DIR") {
                    Some(run) if flatpak => run.join("app").join(FLATPAK_APP_ID),
                    Some(run) => run.join("rooty"),
                    None => tmp_runtime(Path::new("/tmp"), &env),
                };
                Self {
                    config: base("XDG_CONFIG_HOME", ".config").join("rooty"),
                    data: base("XDG_DATA_HOME", ".local/share").join("rooty"),
                    logs: state.join("logs"),
                    state,
                    ssh,
                    runtime,
                }
            }
            Os::MacOs => {
                let config = home
                    .join("Library/Application Support")
                    .join(FLATPAK_APP_ID);
                let tmp = abs("TMPDIR").unwrap_or_else(|| PathBuf::from("/tmp"));
                Self {
                    state: config.join("state"),
                    data: config.clone(),
                    logs: home.join("Library/Logs/Rooty"),
                    config,
                    ssh,
                    runtime: tmp_runtime(&tmp, &env),
                }
            }
            Os::Windows => {
                let roaming = abs("APPDATA").unwrap_or_else(|| home.join("AppData\\Roaming"));
                let local = abs("LOCALAPPDATA").unwrap_or_else(|| home.join("AppData\\Local"));
                let local = local.join("rooty").join("Rooty");
                Self {
                    config: roaming.join("rooty").join("Rooty").join("config"),
                    runtime: local.join("state"),
                    state: local.join("state"),
                    data: local.join("data"),
                    logs: local.join("logs"),
                    ssh,
                }
            }
        }
    }
}

/// `<tmp>/rooty-<user>`; the user name keeps users apart in a shared `/tmp`.
fn tmp_runtime(tmp: &Path, env: &impl Fn(&str) -> Option<String>) -> PathBuf {
    let user = env("USER")
        .or_else(|| env("LOGNAME"))
        .unwrap_or_else(|| "user".into());
    let user: String = user
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    tmp.join(format!("rooty-{user}"))
}

/// Flatpak's own XDG folders under `~/.var/app/<id>/`.
fn fallback_flatpak(key: &str) -> &'static str {
    match key {
        "XDG_CONFIG_HOME" => "config",
        "XDG_DATA_HOME" => "data",
        _ => ".local/state",
    }
}

/// Whether this process runs in the Flatpak sandbox (`/.flatpak-info` exists).
#[must_use]
pub fn in_flatpak() -> bool {
    cfg!(target_os = "linux") && Path::new("/.flatpak-info").exists()
}
