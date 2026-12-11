//! Screen-reader support for a terminal (FR-010d): new output split into lines for the
//! announcement throttle ([`crate::core::a11y_throttle`]), and line-by-line review of the
//! screen and scrollback. The view turns both into live-region text.

use crate::core::emulator::strip_escapes;

/// Splits raw output into finished lines of plain text.
#[derive(Debug, Default, Clone)]
pub struct OutputLines {
    partial: String,
}

/// Longest unfinished line kept; a program that never ends a line is not read until it does.
const MAX_PARTIAL: usize = 4096;

impl OutputLines {
    /// Adds output; returns the lines it finished. Carriage-return rewrites (progress bars)
    /// keep only the last version of a line; blank lines are dropped.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.partial.push_str(&String::from_utf8_lossy(bytes));
        let Some(end) = self.partial.rfind('\n') else {
            if self.partial.len() > MAX_PARTIAL {
                self.partial.clear();
            }
            return Vec::new();
        };
        let rest = self.partial.split_off(end + 1);
        let done = std::mem::replace(&mut self.partial, rest);
        done.split('\n')
            .map(|l| {
                let last = l.rsplit('\r').find(|s| !s.is_empty()).unwrap_or("");
                strip_escapes(last).trim_end().to_owned()
            })
            .filter(|l| !l.trim().is_empty())
            .collect()
    }
}

/// A review movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// One line up.
    Up,
    /// One line down.
    Down,
    /// One page up.
    PageUp,
    /// One page down.
    PageDown,
    /// The first line of the scrollback.
    Top,
    /// The last line.
    Bottom,
}

/// Line review over a copy of the scrollback and screen taken when review starts, so output
/// arriving meanwhile does not move the reader's place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Review {
    lines: Vec<String>,
    at: usize,
}

impl Review {
    /// Starts on the last non-blank line (where the newest output is).
    #[must_use]
    pub fn open(mut lines: Vec<String>) -> Self {
        while lines.len() > 1 && lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        let at = lines.len() - 1;
        Self { lines, at }
    }

    /// Moves; `page` is the screen height. Returns `false` when already at that edge.
    pub fn go(&mut self, to: Move, page: usize) -> bool {
        let last = self.lines.len() - 1;
        let page = page.max(1);
        let next = match to {
            Move::Up => self.at.saturating_sub(1),
            Move::Down => (self.at + 1).min(last),
            Move::PageUp => self.at.saturating_sub(page),
            Move::PageDown => (self.at + page).min(last),
            Move::Top => 0,
            Move::Bottom => last,
        };
        let moved = next != self.at;
        self.at = next;
        moved
    }

    /// The current line's text (empty for a blank line).
    #[must_use]
    pub fn line(&self) -> &str {
        &self.lines[self.at]
    }

    /// The current line number, from 1, and the number of lines.
    #[must_use]
    pub fn position(&self) -> (usize, usize) {
        (self.at + 1, self.lines.len())
    }
}
