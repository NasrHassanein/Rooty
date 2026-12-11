//! Shared SSH command builder: `ssh -G`, `-F`, Flatpak prefix (research R1, R29).

use std::ffi::OsString;
use std::path::Path;

use rooty_ssh::command::{Sandbox, SshCommand};

fn strs(v: &[OsString]) -> Vec<String> {
    v.iter().map(|s| s.to_string_lossy().into_owned()).collect()
}

#[test]
fn print_config_with_a_chosen_file() {
    let (prog, args) = SshCommand::new(Sandbox::None)
        .config_file(Path::new("/x/my config"))
        .print_config("web1")
        .argv();
    assert_eq!(prog, "ssh");
    assert_eq!(strs(&args), ["-F", "/x/my config", "-G", "web1"]);
}

#[test]
fn flatpak_runs_the_host_ssh() {
    let (prog, args) = SshCommand::new(Sandbox::Flatpak).print_config("a").argv();
    assert_eq!(prog, "flatpak-spawn");
    assert_eq!(strs(&args), ["--host", "ssh", "-G", "a"]);
}
