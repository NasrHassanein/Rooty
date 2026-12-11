//! What a terminal tab draws, without GPUI: the visible rows of the emulator (with the
//! scrollback position) as runs of equally styled cells, colors resolved through the
//! profile's theme palette, and the cursor (FR-017a, FR-017g). The element only paints this.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions as _;
use alacritty_terminal::term::Term;
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor};
use rooty_settings::settings::CursorStyle;
use rooty_settings::themes::{Palette, Rgb};

/// How a run of cells looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent text attributes")]
pub struct Style {
    /// Text color.
    pub fg: Rgb,
    /// Background, `None` = the terminal background.
    pub bg: Option<Rgb>,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Struck through.
    pub strike: bool,
}

/// Cells with the same look, starting at `col`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    /// First column.
    pub col: usize,
    /// Number of columns covered (a wide character covers 2).
    pub cols: usize,
    /// The characters.
    pub text: String,
    /// The look.
    pub style: Style,
}

/// Where and how to draw the cursor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    /// Visible row.
    pub row: usize,
    /// Column.
    pub col: usize,
    /// Shape.
    pub style: CursorStyle,
    /// Whether it blinks.
    pub blink: bool,
    /// Color.
    pub color: Rgb,
}

/// One frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Visible rows, top first.
    pub rows: Vec<Vec<Run>>,
    /// Background of the whole terminal.
    pub background: Rgb,
    /// The cursor, `None` when hidden or scrolled out of view.
    pub cursor: Option<Cursor>,
    /// Lines scrolled back from the bottom.
    pub display_offset: usize,
}

/// xterm's 256-color table for indices 16–255.
#[must_use]
pub fn indexed(i: u8) -> Option<Rgb> {
    match i {
        0..=15 => None,
        16..=231 => {
            let n = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            Some(Rgb(level(n / 36), level((n / 6) % 6), level(n % 6)))
        }
        232..=255 => {
            let v = 8 + (i - 232) * 10;
            Some(Rgb(v, v, v))
        }
    }
}

fn dim(c: Rgb) -> Rgb {
    c.over(Rgb(0, 0, 0), 0.66)
}

/// Resolves terminal colors: the program's overrides (OSC 4/10/11) first, then the palette.
struct Colors<'a> {
    palette: &'a Palette,
    overrides: &'a alacritty_terminal::term::color::Colors,
}

impl Colors<'_> {
    fn over(&self, index: usize) -> Option<Rgb> {
        self.overrides[index].map(|c| Rgb(c.r, c.g, c.b))
    }

    fn resolve(&self, color: Color) -> Rgb {
        match color {
            Color::Spec(c) => Rgb(c.r, c.g, c.b),
            Color::Indexed(i) => self
                .over(usize::from(i))
                .or_else(|| indexed(i))
                .unwrap_or_else(|| self.palette.ansi[usize::from(i % 16)]),
            Color::Named(n) => self.named(n),
        }
    }

    fn named(&self, n: NamedColor) -> Rgb {
        let index = n as usize;
        if let Some(c) = self.over(index) {
            return c;
        }
        match n {
            NamedColor::Foreground | NamedColor::BrightForeground => self.palette.foreground,
            NamedColor::Background => self.palette.background,
            NamedColor::Cursor => self.palette.cursor,
            NamedColor::DimForeground => dim(self.palette.foreground),
            _ if index < 16 => self.palette.ansi[index],
            // Dim black … dim white follow the background, cursor and dim-foreground slots.
            _ => dim(self.palette.ansi[(index - NamedColor::DimBlack as usize) % 8]),
        }
    }
}

fn cell_style(colors: &Colors<'_>, cell: &Cell, background: Rgb, selection: Option<Rgb>) -> Style {
    let mut fg = colors.resolve(cell.fg);
    let mut bg = colors.resolve(cell.bg);
    if cell.flags.contains(Flags::BOLD)
        && let Color::Named(n) = cell.fg
        && (n as usize) < 8
    {
        // Bold uses the bright variant of the first 8 colors, as most terminals do.
        fg = colors.named(n.to_bright());
    }
    if cell.flags.contains(Flags::DIM) {
        fg = dim(fg);
    }
    let inverse = cell.flags.contains(Flags::INVERSE);
    if inverse {
        std::mem::swap(&mut fg, &mut bg);
    }
    if cell.flags.contains(Flags::HIDDEN) {
        fg = bg;
    }
    if let Some(sel) = selection {
        bg = sel;
    }
    Style {
        fg,
        bg: (bg != background || inverse || selection.is_some()).then_some(bg),
        bold: cell.flags.contains(Flags::BOLD),
        italic: cell.flags.contains(Flags::ITALIC),
        underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
        strike: cell.flags.contains(Flags::STRIKEOUT),
    }
}

/// Adds a cell to its row, growing the last run when it continues it.
fn push_cell(runs: &mut Vec<Run>, col: usize, cell: &Cell, style: Style) {
    let wide = cell.flags.contains(Flags::WIDE_CHAR);
    let combining = cell.zerowidth();
    if let Some(last) = runs.last_mut()
        && !wide
        && combining.is_none()
        && last.col + last.cols == col
        && last.style == style
        // Only runs of one character per column grow, so every character stays on its
        // column (wide and combining characters start new runs).
        && last.text.chars().count() == last.cols
    {
        last.text.push(cell.c);
        last.cols += 1;
        return;
    }
    let mut text = String::from(cell.c);
    if let Some(extra) = combining {
        text.extend(extra);
    }
    runs.push(Run {
        col,
        cols: if wide { 2 } else { 1 },
        text,
        style,
    });
}

/// Trailing plain blanks draw nothing.
fn trim_trailing(runs: &mut Vec<Run>) {
    if let Some(last) = runs.last_mut()
        && last.style.bg.is_none()
        && !last.style.underline
        && !last.style.strike
    {
        let kept = last.text.trim_end_matches(' ').len();
        last.cols -= last.text.len() - kept;
        last.text.truncate(kept);
        if last.text.is_empty() {
            runs.pop();
        }
    }
}

/// Builds the frame for the current emulator state.
#[must_use]
pub fn build<T: EventListener>(
    term: &Term<T>,
    palette: &Palette,
    style: CursorStyle,
    blink: bool,
) -> Frame {
    let content = term.renderable_content();
    let colors = Colors {
        palette,
        overrides: content.colors,
    };
    let offset = i32::try_from(content.display_offset).unwrap_or(i32::MAX);
    let lines = term.screen_lines();
    let mut rows: Vec<Vec<Run>> = vec![Vec::new(); lines];
    for indexed in content.display_iter {
        let cell = indexed.cell;
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        let Ok(row) = usize::try_from(indexed.point.line.0 + offset) else {
            continue;
        };
        let Some(runs) = rows.get_mut(row) else {
            continue;
        };
        let selected = content
            .selection
            .is_some_and(|s| s.contains(indexed.point))
            .then_some(palette.selection);
        let style = cell_style(&colors, cell, palette.background, selected);
        push_cell(runs, indexed.point.column.0, cell, style);
    }
    rows.iter_mut().for_each(trim_trailing);
    let cursor = (content.cursor.shape != CursorShape::Hidden)
        .then(|| {
            let row = usize::try_from(content.cursor.point.line.0 + offset).ok()?;
            (row < lines).then(|| Cursor {
                row,
                col: content.cursor.point.column.0,
                style,
                blink,
                color: colors.named(NamedColor::Cursor),
            })
        })
        .flatten();
    Frame {
        rows,
        background: palette.background,
        cursor,
        display_offset: content.display_offset,
    }
}
