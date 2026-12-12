//! Windows launcher stub (`Rooty.exe`): starts the current `app-<version>` folder and rolls
//! back to the previous one after two failed starts (FR-028a, research R13).

use std::process::{Command, ExitCode};

use rooty_launcher::{FILE_ENV, FILE_NAME, prepare};

fn main() -> ExitCode {
    let Some(root) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(std::path::Path::to_path_buf))
    else {
        return ExitCode::FAILURE;
    };
    match prepare(&root) {
        Ok((_, exe)) => {
            let started = Command::new(exe)
                .args(std::env::args_os().skip(1))
                .env(FILE_ENV, root.join(FILE_NAME))
                .spawn();
            if started.is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("Rooty could not start: {e}");
            ExitCode::FAILURE
        }
    }
}
