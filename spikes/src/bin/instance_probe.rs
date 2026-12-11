//! Spike T011 (part 1): single instance (research R18).
//!
//! `instance_probe all <state dir>` starts a primary copy of itself, then a secondary that
//! must forward a request and get an acknowledgement, then a secondary that claims a
//! different OS session and must refuse. Prints `SPIKE instance ...` lines.
//!
//! Lock: `std::fs::File::try_lock` on `<state>/instance.lock`. Channel: `interprocess`
//! local socket (Unix socket file under the state dir; named pipe on Windows).

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};

fn log(key: &str, value: impl std::fmt::Display) {
    println!("SPIKE instance {key}={value}");
}

fn session_id() -> String {
    if let Ok(fake) = std::env::var("SPIKE_FAKE_SESSION") {
        return fake;
    }
    #[cfg(target_os = "linux")]
    {
        std::env::var("XDG_SESSION_ID").unwrap_or_else(|_| "unknown".into())
    }
    #[cfg(target_os = "macos")]
    {
        // Audit session ID of this process (`getaudit_addr` in libbsm).
        #[repr(C)]
        struct AuditinfoAddr {
            ai_auid: u32,
            ai_mask: [u32; 2],
            ai_termid: [u32; 6],
            ai_asid: i32,
            ai_flags: u64,
        }
        unsafe extern "C" {
            fn getaudit_addr(info: *mut AuditinfoAddr, len: i32) -> i32;
        }
        let mut info: AuditinfoAddr = unsafe { std::mem::zeroed() };
        let rc = unsafe { getaudit_addr(&mut info, std::mem::size_of::<AuditinfoAddr>() as i32) };
        if rc == 0 { info.ai_asid.to_string() } else { format!("error{rc}") }
    }
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
        }
        let mut s = 0u32;
        let ok = unsafe { ProcessIdToSessionId(std::process::id(), &mut s) };
        if ok != 0 { s.to_string() } else { "error".into() }
    }
}

fn socket_name(state: &Path) -> std::io::Result<Name<'static>> {
    #[cfg(windows)]
    {
        use interprocess::local_socket::GenericNamespaced;
        let _ = state;
        let user = std::env::var("USERNAME").unwrap_or_default();
        format!("rooty-spike-{user}").to_ns_name::<GenericNamespaced>().map(|n| n.into_owned())
    }
    #[cfg(not(windows))]
    {
        use interprocess::local_socket::GenericFilePath;
        state.join("instance.sock").to_fs_name::<GenericFilePath>().map(|n| n.into_owned())
    }
}

fn run(state: &Path, request: &str) -> std::io::Result<()> {
    fs::create_dir_all(state)?;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).open(state.join("instance.lock"))?;
    match lock.try_lock() {
        Ok(()) => primary(state, lock),
        Err(_) => secondary(state, request),
    }
}

fn primary(state: &Path, _lock: File) -> std::io::Result<()> {
    fs::write(state.join("instance.json"), session_id())?;
    let listener = ListenerOptions::new().name(socket_name(state)?).try_overwrite(true).create_sync()?;
    log("primary", format!("session={}", session_id()));
    // Serve until a "quit" request arrives.
    for conn in listener.incoming() {
        let mut conn = BufReader::new(conn?);
        let mut line = String::new();
        conn.read_line(&mut line)?;
        log("primary_received", line.trim());
        conn.get_mut().write_all(b"ack\n")?;
        if line.trim() == "quit" {
            break;
        }
    }
    Ok(())
}

fn secondary(state: &Path, request: &str) -> std::io::Result<()> {
    let theirs = fs::read_to_string(state.join("instance.json")).unwrap_or_default();
    let mine = session_id();
    if theirs.trim() != mine {
        log("secondary", format!("other_session theirs={} mine={mine}", theirs.trim()));
        return Ok(());
    }
    let t = Instant::now();
    let mut conn = BufReader::new(Stream::connect(socket_name(state)?)?);
    conn.get_mut().write_all(format!("{request}\n").as_bytes())?;
    let mut ack = String::new();
    conn.read_line(&mut ack)?;
    log("secondary", format!("forwarded {request} reply={} ms={}", ack.trim(), t.elapsed().as_millis()));
    Ok(())
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let state = Path::new(args.get(1).map(String::as_str).unwrap_or("instance-state")).to_path_buf();
    match args.first().map(String::as_str) {
        Some("run") => run(&state, args.get(2).map(String::as_str).unwrap_or("focus")),
        Some("all") => {
            log("os", std::env::consts::OS);
            log("session", session_id());
            let _ = fs::remove_dir_all(&state);
            let me = std::env::current_exe()?;
            let s = state.display().to_string();
            let mut primary = Command::new(&me).args(["run", &s, "-"]).spawn()?;
            std::thread::sleep(Duration::from_millis(800));
            let out = Command::new(&me).args(["run", &s, "open-host web1"]).output()?;
            print!("{}", String::from_utf8_lossy(&out.stdout));
            let out = Command::new(&me)
                .args(["run", &s, "open-host db1"])
                .env("SPIKE_FAKE_SESSION", "other-session")
                .output()?;
            print!("{}", String::from_utf8_lossy(&out.stdout));
            let _ = Command::new(&me).args(["run", &s, "quit"]).output()?;
            let status = primary.wait()?;
            log("primary_exit", format!("{status:?}"));
            Ok(())
        }
        _ => {
            eprintln!("usage: instance_probe all <state dir>");
            std::process::exit(2)
        }
    }
}
