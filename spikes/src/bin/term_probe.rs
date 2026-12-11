//! Spike T010: PTY (ConPTY on Windows) + alacritty_terminal grid, headless.
//!
//! Usage: `term_probe [--input TEXT] [--input2 TEXT] [--seconds N] -- <program> [args...]`
//! (`--input2` is typed at 3 s, after the resize.)
//! Spawns the program in a 80x24 PTY, optionally types TEXT (with `\r`) after 1 s,
//! resizes to 100x30 after 2 s, feeds every byte into an alacritty `Term`, and finally
//! prints the visible grid as `SPIKE term row=...` lines plus colour/size facts.

use std::io::{Read, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::{Color, NamedColor, Processor};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};

/// Collects replies the terminal wants to send back to the program (cursor-position and
/// device-attribute reports). ConPTY waits for the cursor-position reply before it
/// forwards any output, so these must be written back to the PTY.
struct Replies(mpsc::Sender<String>);
impl EventListener for Replies {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(text) = event {
            let _ = self.0.send(text);
        }
    }
}

struct Size {
    cols: usize,
    lines: usize,
}
impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.lines
    }
    fn screen_lines(&self) -> usize {
        self.lines
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

fn log(key: &str, value: impl std::fmt::Display) {
    println!("SPIKE term {key}={value}");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut input = None;
    let mut input2: Option<String> = None;
    let mut seconds = 6u64;
    let mut winch = false;
    while let Some(a) = args.first().cloned() {
        match a.as_str() {
            "--input" => {
                input = Some(args[1].clone());
                args.drain(..2);
            }
            "--input2" => {
                input2 = Some(args[1].clone());
                args.drain(..2);
            }
            "--winch" => {
                winch = true;
                args.remove(0);
            }
            "--seconds" => {
                seconds = args[1].parse()?;
                args.drain(..2);
            }
            "--" => {
                args.remove(0);
                break;
            }
            _ => break,
        }
    }
    let (program, rest) = args.split_first().ok_or("missing program")?;

    let pty = native_pty_system();
    let pair = pty.openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })?;
    let mut cmd = CommandBuilder::new(program);
    cmd.args(rest);
    cmd.env("TERM", "xterm-256color");
    let started = Instant::now();
    let mut child = pair.slave.spawn_command(cmd)?;
    drop(pair.slave);
    log("spawned", format!("{program} {}", rest.join(" ")));

    let mut reader = pair.master.try_clone_reader()?;
    let mut writer = pair.master.take_writer()?;
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    let (reply_tx, reply_rx) = mpsc::channel::<String>();
    let mut term = Term::new(Config::default(), &Size { cols: 80, lines: 24 }, Replies(reply_tx));
    let mut replies = 0usize;
    let mut parser: Processor = Processor::new();
    let mut typed = false;
    let mut resized = false;
    let mut typed2 = false;
    let mut bytes = 0usize;
    let mut first_byte_ms = None;
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < deadline {
        if let Ok(chunk) = rx.recv_timeout(Duration::from_millis(50)) {
            first_byte_ms.get_or_insert(started.elapsed().as_millis());
            bytes += chunk.len();
            parser.advance(&mut term, &chunk);
        }
        while let Ok(reply) = reply_rx.try_recv() {
            writer.write_all(reply.as_bytes())?;
            writer.flush()?;
            replies += 1;
        }
        let t = started.elapsed();
        if !typed && t > Duration::from_secs(1) {
            typed = true;
            if let Some(text) = &input {
                writer.write_all(text.replace("\\r", "\r").as_bytes())?;
                writer.flush()?;
                log("typed", text);
            }
        }
        if !resized && t > Duration::from_secs(2) {
            resized = true;
            pair.master.resize(PtySize { rows: 30, cols: 100, pixel_width: 0, pixel_height: 0 })?;
            term.resize(Size { cols: 100, lines: 30 });
            log("resized", "100x30");
            // Flatpak: the host process is not in the PTY's foreground group, so tell the
            // `flatpak-spawn` child, which forwards signals to it.
            if winch {
                if let Some(pid) = child.process_id() {
                    let r = std::process::Command::new("kill").args([std::env::var("SPIKE_WINCH_SIGNAL").map(|s| format!("-{s}")).unwrap_or("-WINCH".into()), pid.to_string()]).status();
                    log("sigwinch_sent", format!("pid={pid} {r:?}"));
                }
            }
        }
        if !typed2 && t > Duration::from_secs(3) {
            typed2 = true;
            if let Some(text) = &input2 {
                writer.write_all(text.replace("\\r", "\r").as_bytes())?;
                writer.flush()?;
                log("typed2", text);
            }
        }
        if let Ok(Some(status)) = child.try_wait() {
            // Drain what is left, then stop.
            while let Ok(chunk) = rx.recv_timeout(Duration::from_millis(300)) {
                bytes += chunk.len();
                parser.advance(&mut term, &chunk);
            }
            log("exit", format!("{status:?}"));
            break;
        }
    }
    let _ = child.kill();
    log("bytes", bytes);
    log("replies_written", replies);
    log("first_byte_ms", format!("{first_byte_ms:?}"));
    let grid = term.grid();
    log("grid", format!("{}x{}", grid.columns(), grid.screen_lines()));
    for line in 0..grid.screen_lines() {
        let row: String = (0..grid.columns())
            .map(|c| grid[Point::new(Line(line as i32), Column(c))].c)
            .collect();
        let row = row.trim_end();
        if !row.is_empty() {
            log("row", row);
        }
    }
    // Report the first cell that is not default-coloured (proves SGR parsing).
    'outer: for line in 0..grid.screen_lines() {
        for c in 0..grid.columns() {
            let cell = &grid[Point::new(Line(line as i32), Column(c))];
            if cell.fg != Color::Named(NamedColor::Foreground) && cell.c != ' ' {
                log("first_coloured_cell", format!("{:?} at {line},{c} fg={:?}", cell.c, cell.fg));
                break 'outer;
            }
        }
    }
    Ok(())
}
