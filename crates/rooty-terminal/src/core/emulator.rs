//! The terminal emulator (`alacritty_terminal`, research R4) plus what Rooty needs around it:
//! events for the sequence policy, replies to write back, and a short text tail of the
//! output for explaining why `ssh` ended.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::Processor;

use crate::core::pty::Size;

/// Default scrollback lines (FR-017g); the setting allows 1,000–100,000.
pub const DEFAULT_SCROLLBACK: usize = 10_000;
/// Scrollback limits.
pub const SCROLLBACK_RANGE: std::ops::RangeInclusive<usize> = 1_000..=100_000;
/// Bytes of output text kept for diagnosis.
pub const TAIL_BYTES: usize = 4096;

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<Event>>>);

impl EventListener for Events {
    fn send_event(&self, event: Event) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }
}

struct Dims(Size);

impl Dimensions for Dims {
    fn total_lines(&self) -> usize {
        usize::from(self.0.rows)
    }
    fn screen_lines(&self) -> usize {
        usize::from(self.0.rows)
    }
    fn columns(&self) -> usize {
        usize::from(self.0.cols)
    }
}

/// Emulator state for one tab.
pub struct Emulator {
    term: Term<Events>,
    parser: Processor,
    events: Events,
    tail: VecDeque<u8>,
}

impl std::fmt::Debug for Emulator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Emulator").finish_non_exhaustive()
    }
}

impl Emulator {
    /// A blank terminal. `scrollback` is clamped to [`SCROLLBACK_RANGE`]. Clipboard reads
    /// (OSC 52 paste) are never handled; writes are reported for the policy (FR-017e).
    #[must_use]
    pub fn new(size: Size, scrollback: usize) -> Self {
        let config = Config {
            scrolling_history: scrollback.clamp(*SCROLLBACK_RANGE.start(), *SCROLLBACK_RANGE.end()),
            osc52: alacritty_terminal::term::Osc52::OnlyCopy,
            ..Config::default()
        };
        let events = Events::default();
        Self {
            term: Term::new(config, &Dims(size), events.clone()),
            parser: Processor::new(),
            events,
            tail: VecDeque::new(),
        }
    }

    /// Feeds output from the PTY.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.parser.advance(&mut self.term, bytes);
        self.tail.extend(bytes);
        let excess = self.tail.len().saturating_sub(TAIL_BYTES);
        self.tail.drain(..excess);
    }

    /// Takes the events produced since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut *self.events.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Resizes the grid.
    pub fn resize(&mut self, size: Size) {
        self.term.resize(Dims(size));
    }

    /// Scrolls the view `lines` up (positive) or down (negative) through the scrollback.
    pub fn scroll(&mut self, lines: i32) {
        self.term
            .scroll_display(alacritty_terminal::grid::Scroll::Delta(lines));
    }

    /// Back to the newest output (typing does this).
    pub fn scroll_to_bottom(&mut self) {
        self.term
            .scroll_display(alacritty_terminal::grid::Scroll::Bottom);
    }

    /// Whether the program enabled bracketed paste.
    #[must_use]
    pub fn bracketed_paste(&self) -> bool {
        self.term
            .mode()
            .contains(alacritty_terminal::term::TermMode::BRACKETED_PASTE)
    }

    /// Whether arrow keys send application sequences (`ESC O A`).
    #[must_use]
    pub fn app_cursor(&self) -> bool {
        self.term
            .mode()
            .contains(alacritty_terminal::term::TermMode::APP_CURSOR)
    }

    /// Lines of scrollback currently held.
    #[must_use]
    pub fn history_lines(&self) -> usize {
        use alacritty_terminal::grid::Dimensions as _;
        self.term.grid().history_size()
    }

    /// The emulator (for rendering).
    #[must_use]
    pub fn term(&self) -> &Term<impl EventListener> {
        &self.term
    }

    /// Visible rows as text, trailing blanks removed.
    #[must_use]
    pub fn screen_text(&self) -> Vec<String> {
        let grid = self.term.grid();
        (0..grid.screen_lines())
            .map(|line| {
                let line = i32::try_from(line).unwrap_or(i32::MAX);
                let row: String = (0..grid.columns())
                    .map(|c| grid[Point::new(Line(line), Column(c))].c)
                    .collect();
                row.trim_end().to_owned()
            })
            .collect()
    }

    /// The last output as plain text (escape sequences removed), for diagnosis.
    #[must_use]
    pub fn tail_text(&self) -> String {
        let (a, b) = self.tail.as_slices();
        strip_escapes(&String::from_utf8_lossy(&[a, b].concat()))
    }
}

/// Removes ANSI escape sequences (CSI, OSC and two-byte escapes) from `text`.
#[must_use]
pub fn strip_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\u{1b}' {
            if c != '\r' {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            Some('[') => {
                for c in chars.by_ref() {
                    if ('@'..='~').contains(&c) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\u{7}' || (c == '\u{1b}' && chars.peek() == Some(&'\\')) {
                        if c == '\u{1b}' {
                            chars.next();
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}
