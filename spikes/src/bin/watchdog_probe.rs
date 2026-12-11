//! Spike T016: update start-failure detection and rollback (research R13, R30).
//!
//! `watchdog_probe all <work dir>` runs three experiments and prints `SPIKE watchdog ...`:
//! 1. launcher: a separate launcher starts `app-2` (hangs, then crashes), counts failed
//!    starts, and after 2 switches back to `app-1`, which reaches the success marker.
//!    This is the Windows layout (a running EXE cannot be replaced).
//! 2. guard: the app itself increments the counter before any UI and runs a watchdog
//!    thread; on the 2nd failure it restores `previous` over `current` and relaunches.
//!    This is the macOS / AppImage layout.
//! 3. rename_running: can the folder / file of a running executable be renamed?
//!
//! The "app" is this same binary copied into a folder next to a `mode.txt`
//! (`ok`, `hang` or `crash`). Timeouts are 4 s instead of the product's 60 s.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(4);

fn log(key: &str, value: impl std::fmt::Display) {
    println!("SPIKE watchdog {key}={value}");
}

fn exe_name() -> &'static str {
    if cfg!(windows) { "app.exe" } else { "app" }
}

/// Copies this binary into `dir` as the app with the given start behaviour.
fn install(dir: &Path, mode: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let exe = dir.join(exe_name());
    fs::copy(std::env::current_exe()?, &exe)?;
    fs::write(dir.join("mode.txt"), mode)?;
    Ok(exe)
}

fn read_num(p: &Path) -> u32 {
    fs::read_to_string(p).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// Behaviour of an installed app copy. `marker` is written on a successful start.
fn run_app(marker: &Path, guard_root: Option<&Path>) -> ! {
    let me = std::env::current_exe().expect("exe");
    let dir = me.parent().expect("dir").to_path_buf();
    let mode = fs::read_to_string(dir.join("mode.txt")).unwrap_or_default();
    if let Some(root) = guard_root {
        // Early guard (before any UI): count the attempt, start the watchdog.
        let counter = root.join("failed_starts");
        let n = read_num(&counter) + 1;
        fs::write(&counter, n.to_string()).expect("counter");
        if n > 2 {
            // Already restored: nothing to roll back to, run normally.
        } else {
            let root = root.to_path_buf();
            let marker = marker.to_path_buf();
            std::thread::spawn(move || {
                std::thread::sleep(TIMEOUT);
                if marker.exists() {
                    return;
                }
                guard_fail(&root, &marker, n);
            });
            std::panic::set_hook(Box::new(|_| {}));
        }
    }
    match mode.trim() {
        "hang" => loop {
            std::thread::sleep(Duration::from_secs(3600));
        },
        "crash" => {
            if let Some(root) = guard_root {
                // A crash is noticed on the next start in the guard model; the guard
                // in the *next* process sees the counter. Emulate by restoring now if due.
                let n = read_num(&root.join("failed_starts"));
                if n >= 2 {
                    guard_fail(root, marker, n);
                }
            }
            std::process::abort()
        }
        _ => {
            fs::write(marker, dir.display().to_string()).expect("marker");
            if let Some(root) = guard_root {
                fs::write(root.join("failed_starts"), "0").expect("reset");
            }
            std::process::exit(0)
        }
    }
}

/// Guard watchdog fired (or a crash was counted): restore after the 2nd failure.
fn guard_fail(root: &Path, marker: &Path, n: u32) -> ! {
    if n >= 2 {
        let cur = root.join("current");
        let prev = root.join("previous");
        let failed = root.join("failed");
        let r1 = fs::rename(&cur, &failed);
        let r2 = fs::rename(&prev, &cur);
        println!("SPIKE watchdog guard_restore rename_current={r1:?} rename_previous={r2:?}");
        let _ = Command::new(cur.join(exe_name()))
            .args(["app-guard", &root.display().to_string(), &marker.display().to_string()])
            .spawn();
    }
    std::process::exit(3)
}

fn wait_marker(child: &mut Child, marker: &Path) -> &'static str {
    let start = Instant::now();
    loop {
        if marker.exists() {
            return "ok";
        }
        if let Ok(Some(_)) = child.try_wait() {
            if marker.exists() {
                return "ok";
            }
            return "crashed";
        }
        if start.elapsed() > TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return "hung_killed";
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn launcher(work: &Path) -> std::io::Result<()> {
    let root = work.join("launcher");
    let _ = fs::remove_dir_all(&root);
    install(&root.join("app-1"), "ok")?;
    let new = install(&root.join("app-2"), "hang")?;
    let marker = root.join("success");
    let mut current = "app-2";
    let mut failed = 0;
    for attempt in 1..=4 {
        // Attempt 2 of the new build crashes instead of hanging.
        if attempt == 2 {
            fs::write(new.parent().unwrap().join("mode.txt"), "crash")?;
        }
        let _ = fs::remove_file(&marker);
        let exe = root.join(current).join(exe_name());
        let mut child = Command::new(&exe)
            .args(["app", &marker.display().to_string()])
            .spawn()?;
        let t = Instant::now();
        let result = wait_marker(&mut child, &marker);
        log("launcher_attempt", format!("{attempt} {current} {result} ms={}", t.elapsed().as_millis()));
        if result == "ok" {
            log("launcher_result", format!("running {current} after {failed} failed starts"));
            return Ok(());
        }
        failed += 1;
        if failed >= 2 && current == "app-2" {
            current = "app-1";
            log("launcher_rollback", "app-2 -> app-1");
        }
    }
    log("launcher_result", "FAILED");
    Ok(())
}

fn guard(work: &Path, mode: &str) -> std::io::Result<()> {
    let root = work.join(format!("guard-{mode}"));
    let _ = fs::remove_dir_all(&root);
    install(&root.join("previous"), "ok")?;
    install(&root.join("current"), mode)?;
    let marker = root.join("success");
    for attempt in 1..=2 {
        let exe = root.join("current").join(exe_name());
        let mut child = Command::new(&exe)
            .args(["app-guard", &root.display().to_string(), &marker.display().to_string()])
            .spawn()?;
        let status = child.wait()?;
        log("guard_attempt", format!("{mode} {attempt} exit={status:?} counter={}", read_num(&root.join("failed_starts"))));
    }
    // The restored build was relaunched by the guard; give it a moment.
    let t = Instant::now();
    while !marker.exists() && t.elapsed() < TIMEOUT {
        std::thread::sleep(Duration::from_millis(50));
    }
    let who = fs::read_to_string(&marker).unwrap_or_default();
    log(
        "guard_result",
        format!("{mode} restored_running={} marker_from={who}", marker.exists()),
    );
    Ok(())
}

fn rename_running(work: &Path) -> std::io::Result<()> {
    let root = work.join("rename");
    let _ = fs::remove_dir_all(&root);
    let exe = install(&root.join("app-run"), "hang")?;
    let mut child = Command::new(&exe).args(["app", &root.join("m").display().to_string()]).spawn()?;
    std::thread::sleep(Duration::from_millis(500));
    let file = fs::rename(&exe, root.join("app-run").join("renamed-exe"));
    let dir = fs::rename(root.join("app-run"), root.join("app-moved"));
    log("rename_running_file", format!("{file:?}"));
    log("rename_running_dir", format!("{dir:?}"));
    let _ = child.kill();
    let _ = child.wait();
    Ok(())
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("app") => run_app(Path::new(&args[1]), None),
        Some("app-guard") => run_app(Path::new(&args[2]), Some(Path::new(&args[1]))),
        Some("all") => {
            let work = PathBuf::from(&args[1]);
            fs::create_dir_all(&work)?;
            log("os", std::env::consts::OS);
            launcher(&work)?;
            guard(&work, "hang")?;
            guard(&work, "crash")?;
            rename_running(&work)?;
            Ok(())
        }
        _ => {
            eprintln!("usage: watchdog_probe all <work dir>");
            std::process::exit(2)
        }
    }
}
