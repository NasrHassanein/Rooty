//! Output lines for announcements and line review (FR-010d).
#![allow(clippy::unwrap_used)]

use rooty_terminal::core::emulator::Emulator;
use rooty_terminal::core::pty::Size;
use rooty_terminal::view::a11y::{Move, OutputLines, Review};

#[test]
fn output_is_split_into_finished_plain_lines() {
    let mut out = OutputLines::default();
    assert_eq!(out.push(b"\x1b[32mok\x1b[0m one\r\nhalf"), ["ok one"]);
    assert_eq!(
        out.push(b" done\n\n  \n10%\r50%\r100%\n"),
        ["half done", "100%"]
    );
    assert_eq!(out.push(b"no newline yet"), Vec::<String>::new());
}

#[test]
fn review_moves_over_scrollback_and_screen() {
    let lines: Vec<String> = ["a", "b", "", "c", "d", "", ""].map(String::from).to_vec();
    let mut r = Review::open(lines);
    assert_eq!((r.line(), r.position()), ("d", (5, 5)));
    assert!(!r.go(Move::Down, 2));
    assert!(r.go(Move::PageUp, 2));
    assert_eq!((r.line(), r.position()), ("", (3, 5)));
    assert!(r.go(Move::Top, 2));
    assert_eq!(r.line(), "a");
    assert!(!r.go(Move::Up, 2));
    assert!(r.go(Move::Bottom, 2));
    assert_eq!(r.line(), "d");
}

#[test]
fn review_includes_lines_scrolled_off_the_screen() {
    let mut emu = Emulator::new(Size { rows: 3, cols: 20 }, 100);
    for i in 1..=6 {
        emu.feed(format!("line {i}\r\n").as_bytes());
    }
    let all = emu.all_text();
    assert_eq!(all.first().unwrap(), "line 1");
    assert_eq!(Review::open(all).line(), "line 6");
}
