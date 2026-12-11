//! T020: per-OS folders, including Flatpak (research R11, R29).
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rooty_settings::{Os, Paths};

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + use<> {
    let map: HashMap<String, String> = pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    move |k| map.get(k).cloned()
}

#[cfg(unix)] // Unix path separators
#[test]
fn linux_defaults_follow_xdg_fallbacks() {
    let p = Paths::resolve(Os::Linux, false, Path::new("/home/u"), env(&[]));
    assert_eq!(p.config, PathBuf::from("/home/u/.config/rooty"));
    assert_eq!(p.data, PathBuf::from("/home/u/.local/share/rooty"));
    assert_eq!(p.state, PathBuf::from("/home/u/.local/state/rooty"));
    assert_eq!(p.logs, PathBuf::from("/home/u/.local/state/rooty/logs"));
    assert_eq!(p.ssh, PathBuf::from("/home/u/.ssh"));
}

#[cfg(unix)] // Unix path separators
#[test]
fn socket_folder_is_short_and_per_user() {
    let p = Paths::resolve(
        Os::Linux,
        false,
        Path::new("/home/u"),
        env(&[("XDG_RUNTIME_DIR", "/run/user/1000")]),
    );
    assert_eq!(p.runtime, PathBuf::from("/run/user/1000/rooty"));
    let p = Paths::resolve(
        Os::Linux,
        true,
        Path::new("/home/u"),
        env(&[("XDG_RUNTIME_DIR", "/run/user/1000")]),
    );
    assert_eq!(
        p.runtime,
        PathBuf::from("/run/user/1000/app/dev.rooty.Rooty")
    );
    let p = Paths::resolve(
        Os::Linux,
        false,
        Path::new("/home/u"),
        env(&[("USER", "ann/../x")]),
    );
    assert_eq!(p.runtime, PathBuf::from("/tmp/rooty-annx"));
    let tmp = "/var/folders/xy/abcdefgh/T";
    let p = Paths::resolve(
        Os::MacOs,
        false,
        Path::new("/Users/u"),
        env(&[("TMPDIR", tmp), ("USER", "u")]),
    );
    assert_eq!(p.runtime, PathBuf::from(tmp).join("rooty-u"));
    assert!(p.runtime.join("instance.sock").as_os_str().len() < 104);
}

#[cfg(unix)] // Unix path separators
#[test]
fn linux_uses_absolute_xdg_variables_only() {
    let e = env(&[
        ("XDG_CONFIG_HOME", "/cfg"),
        ("XDG_STATE_HOME", "relative/state"),
    ]);
    let p = Paths::resolve(Os::Linux, false, Path::new("/home/u"), e);
    assert_eq!(p.config, PathBuf::from("/cfg/rooty"));
    assert_eq!(p.state, PathBuf::from("/home/u/.local/state/rooty"));
}

#[cfg(unix)] // Unix path separators
#[test]
fn flatpak_uses_the_app_folder_and_the_real_ssh_folder() {
    let app = "/home/u/.var/app/dev.rooty.Rooty";
    let (cfg, data, state) = (
        format!("{app}/config"),
        format!("{app}/data"),
        format!("{app}/.local/state"),
    );
    let e = env(&[
        ("XDG_CONFIG_HOME", &cfg),
        ("XDG_DATA_HOME", &data),
        ("XDG_STATE_HOME", &state),
    ]);
    let p = Paths::resolve(Os::Linux, true, Path::new("/home/u"), e);
    assert_eq!(p.config, PathBuf::from(format!("{app}/config/rooty")));
    assert_eq!(p.data, PathBuf::from(format!("{app}/data/rooty")));
    assert_eq!(p.state, PathBuf::from(format!("{app}/.local/state/rooty")));
    assert_eq!(p.ssh, PathBuf::from("/home/u/.ssh"));

    // Same folders when the variables are missing.
    let q = Paths::resolve(Os::Linux, true, Path::new("/home/u"), env(&[]));
    assert_eq!(p, q);
}

#[cfg(unix)] // Unix path separators
#[test]
fn macos_folders() {
    let p = Paths::resolve(Os::MacOs, false, Path::new("/Users/u"), env(&[]));
    let support = PathBuf::from("/Users/u/Library/Application Support/dev.rooty.Rooty");
    assert_eq!(p.config, support);
    assert_eq!(p.data, support);
    assert_eq!(p.state, support.join("state"));
    assert_eq!(p.logs, PathBuf::from("/Users/u/Library/Logs/Rooty"));
}

#[cfg(windows)]
#[test]
fn windows_folders() {
    let e = env(&[
        ("APPDATA", r"C:\Users\u\AppData\Roaming"),
        ("LOCALAPPDATA", r"C:\Users\u\AppData\Local"),
    ]);
    let p = Paths::resolve(Os::Windows, false, Path::new(r"C:\Users\u"), e);
    assert_eq!(
        p.config,
        PathBuf::from(r"C:\Users\u\AppData\Roaming\rooty\Rooty\config")
    );
    assert_eq!(
        p.state,
        PathBuf::from(r"C:\Users\u\AppData\Local\rooty\Rooty\state")
    );
    assert_eq!(
        p.data,
        PathBuf::from(r"C:\Users\u\AppData\Local\rooty\Rooty\data")
    );
    assert_eq!(
        p.logs,
        PathBuf::from(r"C:\Users\u\AppData\Local\rooty\Rooty\logs")
    );
    assert_eq!(p.ssh, PathBuf::from(r"C:\Users\u\.ssh"));
}

#[test]
fn current_paths_exist_for_this_user() {
    let p = Paths::current().unwrap();
    assert!(p.config.is_absolute());
    assert!(p.ssh.ends_with(".ssh"));
}
