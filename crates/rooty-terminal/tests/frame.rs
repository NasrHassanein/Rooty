//! T096: what the terminal element draws — palette colors, 256 and true colors, bold,
//! inverse, wide characters on their columns, the cursor and scrollback (FR-017a, FR-017g).
#![allow(clippy::unwrap_used)]

use rooty_settings::settings::CursorStyle;
use rooty_settings::themes::{Rgb, builtins};
use rooty_terminal::core::emulator::Emulator;
use rooty_terminal::core::pty::Size;
use rooty_terminal::view::frame::{Frame, Run, build, indexed};

fn frame_of(bytes: &str) -> (Frame, rooty_settings::themes::Palette) {
    let palette = builtins()[0].dark.clone();
    let mut emu = Emulator::new(Size { cols: 20, rows: 4 }, 1000);
    emu.feed(bytes.as_bytes());
    (build(emu.term(), &palette, CursorStyle::Bar, true), palette)
}

fn texts(row: &[Run]) -> Vec<&str> {
    row.iter().map(|r| r.text.as_str()).collect()
}

#[test]
fn colors_come_from_the_palette_and_the_program() {
    let (f, p) = frame_of("plain \x1b[31mred\x1b[0m \x1b[38;5;196mx\x1b[38;2;1;2;3my\x1b[0m");
    let row = &f.rows[0];
    assert_eq!(texts(row), ["plain ", "red", " ", "x", "y"]);
    assert_eq!(row[0].style.fg, p.foreground);
    assert_eq!(
        row[0].style.bg, None,
        "default background is not painted per run"
    );
    assert_eq!(row[1].style.fg, p.ansi[1]);
    assert_eq!(row[3].style.fg, Rgb(255, 0, 0), "256-color index 196");
    assert_eq!(row[4].style.fg, Rgb(1, 2, 3), "true color");
    assert_eq!((row[1].col, row[3].col, row[4].col), (6, 10, 11));
    assert_eq!(indexed(16), Some(Rgb(0, 0, 0)));
    assert_eq!(indexed(231), Some(Rgb(255, 255, 255)));
    assert_eq!(indexed(232), Some(Rgb(8, 8, 8)));
    assert_eq!(indexed(7), None, "the first 16 come from the theme");
}

#[test]
fn attributes_bold_inverse_and_osc_overrides() {
    let (f, p) = frame_of("\x1b[1;34mB\x1b[0m\x1b[7mI\x1b[0m\x1b[4mU\x1b[9mS\x1b[0m");
    let row = &f.rows[0];
    assert_eq!(row[0].style.fg, p.ansi[12], "bold blue is bright blue");
    assert!(row[0].style.bold);
    assert_eq!(
        (row[1].style.fg, row[1].style.bg),
        (p.background, Some(p.foreground)),
        "inverse"
    );
    assert!(row[2].style.underline && row[3].style.strike);
    let (f, _) = frame_of("\x1b]4;1;rgb:12/34/56\x07\x1b[31mo");
    assert_eq!(
        f.rows[0][0].style.fg,
        Rgb(0x12, 0x34, 0x56),
        "programs may change palette entries"
    );
}

#[test]
fn wide_characters_keep_their_columns() {
    let (f, _) = frame_of("a日本b");
    let row = &f.rows[0];
    assert_eq!(texts(row), ["a", "日", "本", "b"]);
    assert_eq!(
        row.iter().map(|r| (r.col, r.cols)).collect::<Vec<_>>(),
        [(0, 1), (1, 2), (3, 2), (5, 1)]
    );
    let (f, _) = frame_of("e\u{301}x");
    assert_eq!(
        texts(&f.rows[0]),
        ["e\u{301}", "x"],
        "combining marks stay on their cell"
    );
}

#[test]
fn the_cursor_and_trailing_blanks() {
    let (f, _) = frame_of("ab\r\ncd   ");
    let c = f.cursor.unwrap();
    assert_eq!((c.row, c.col, c.style), (1, 5, CursorStyle::Bar));
    assert_eq!(texts(&f.rows[1]), ["cd"], "trailing blanks are not drawn");
    assert_eq!(f.rows[2].len(), 0);
    let (f, _) = frame_of("x\x1b[?25l");
    assert_eq!(f.cursor, None, "hidden by the program");
}

#[test]
fn scrollback_moves_the_view_and_hides_the_cursor() {
    let palette = builtins()[0].dark.clone();
    let mut emu = Emulator::new(Size { cols: 20, rows: 4 }, 1000);
    for i in 0..10 {
        emu.feed(format!("line{i}\r\n").as_bytes());
    }
    assert_eq!(emu.history_lines(), 7);
    let f = build(emu.term(), &palette, CursorStyle::Block, false);
    assert_eq!(texts(&f.rows[0]), ["line7"]);
    emu.scroll(3);
    let f = build(emu.term(), &palette, CursorStyle::Block, false);
    assert_eq!((f.display_offset, texts(&f.rows[0])), (3, vec!["line4"]));
    assert_eq!(f.cursor, None, "the cursor row is below the view");
    emu.scroll_to_bottom();
    assert_eq!(
        build(emu.term(), &palette, CursorStyle::Block, false).display_offset,
        0
    );
    assert!(!emu.bracketed_paste());
    emu.feed(b"\x1b[?2004h\x1b[?1h");
    assert!(emu.bracketed_paste() && emu.app_cursor());
}

#[test]
fn selections_are_highlighted_and_copied() {
    let palette = builtins()[0].dark.clone();
    let mut emu = Emulator::new(Size { cols: 20, rows: 4 }, 1000);
    emu.feed(b"hello world\r\nsecond line");
    emu.start_selection(0, 6, false, false);
    emu.extend_selection(1, 5);
    assert_eq!(emu.selection_text().as_deref(), Some("world\nsecond"));
    let f = build(emu.term(), &palette, CursorStyle::Block, false);
    let sel: Vec<_> = f.rows[0]
        .iter()
        .filter(|r| r.style.bg == Some(palette.selection))
        .collect();
    assert_eq!(sel.first().map(|r| r.col), Some(6));
    emu.start_selection(1, 1, true, false);
    assert_eq!(
        emu.selection_text().as_deref(),
        Some("second"),
        "double click selects a word"
    );
    emu.start_selection(0, 0, false, true);
    assert_eq!(
        emu.selection_text().as_deref(),
        Some("hello world\n"),
        "triple click selects the line"
    );
    emu.clear_selection();
    assert_eq!(emu.selection_text(), None);
}
