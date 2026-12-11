//! Spike T011 (part 2): is `SSH_ASKPASS` honoured by the OS's OpenSSH (Windows above all)?
//!
//! Used as the askpass program. It appends the prompt it was given to the file named by
//! `SPIKE_ASKPASS_LOG` and answers: `yes` to host-key questions, `$SPIKE_ASKPASS_SECRET`
//! (or nothing) to anything else.

use std::io::Write;

fn main() {
    let prompt = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if let Ok(path) = std::env::var("SPIKE_ASKPASS_LOG") {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "PROMPT {}", prompt.replace('\n', " | "));
            for var in ["SSH_ASKPASS_PROMPT", "ROOTY_ASKPASS_TOKEN"] {
                let _ = writeln!(f, "ENV {var}={:?}", std::env::var(var).ok());
            }
        }
    }
    if prompt.contains("fingerprint") || prompt.contains("authenticity") {
        println!("yes");
    } else {
        println!("{}", std::env::var("SPIKE_ASKPASS_SECRET").unwrap_or_default());
    }
}
