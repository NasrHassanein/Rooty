//! Developer tasks for the Rooty workspace (`cargo xtask <task>`).
//!
//! `perf` is the release-gate performance harness (T159).

mod perf;

use std::process::ExitCode;

fn main() -> ExitCode {
    let task = std::env::args().nth(1);
    match task.as_deref() {
        None | Some("help") => {
            println!(
                "usage: cargo xtask <task>\n\ntasks:\n  perf    release-gate timings (use --release)\n  help    show this message"
            );
            ExitCode::SUCCESS
        }
        Some("perf") => perf::run(),
        Some(other) => {
            eprintln!("unknown task: {other}");
            ExitCode::FAILURE
        }
    }
}
