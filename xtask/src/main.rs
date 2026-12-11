//! Developer tasks for the Rooty workspace (`cargo xtask <task>`).
//!
//! `perf` (release-gate performance harness) is added by T159.

use std::process::ExitCode;

fn main() -> ExitCode {
    let task = std::env::args().nth(1);
    match task.as_deref() {
        None | Some("help") => {
            println!("usage: cargo xtask <task>\n\ntasks:\n  help    show this message");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown task: {other}");
            ExitCode::FAILURE
        }
    }
}
