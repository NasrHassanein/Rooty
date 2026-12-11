//! Screen-reader output throttling for terminal tabs (FR-010d): new output lines are
//! announced at most once per 500 ms, lines arriving in between are combined; more than 20
//! lines within 1 s stops reading, and once no output arrives for 1 s, "N lines of output"
//! is announced and normal reading resumes. Skipped lines stay available to line review.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Minimum time between announcements.
pub const MIN_GAP: Duration = Duration::from_millis(500);
/// Window for detecting a flood.
pub const FLOOD_WINDOW: Duration = Duration::from_secs(1);
/// More lines than this within [`FLOOD_WINDOW`] is a flood.
pub const FLOOD_LINES: usize = 20;
/// Quiet time that ends a flood.
pub const QUIET: Duration = Duration::from_secs(1);

/// Something to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Announcement {
    /// These lines, combined.
    Lines(Vec<String>),
    /// "N lines of output" after a flood.
    Summary(usize),
}

/// Throttle state for one tab.
#[derive(Debug, Clone)]
pub struct Throttle {
    enabled: bool,
    pending: Vec<String>,
    arrivals: VecDeque<Instant>,
    last_announcement: Option<Instant>,
    last_output: Option<Instant>,
    flood: Option<usize>,
}

impl Throttle {
    /// A throttle; `enabled` is the "read new output" setting.
    #[must_use]
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            pending: Vec::new(),
            arrivals: VecDeque::new(),
            last_announcement: None,
            last_output: None,
            flood: None,
        }
    }

    /// Turns reading on or off; off drops anything waiting.
    pub fn set_enabled(&mut self, on: bool) {
        self.enabled = on;
        if !on {
            self.pending.clear();
            self.flood = None;
        }
    }

    /// Whether output is currently being counted instead of read.
    #[must_use]
    pub fn flooding(&self) -> bool {
        self.flood.is_some()
    }

    /// New complete output lines arrived at `now` (only while the terminal has focus).
    pub fn on_lines(&mut self, lines: impl IntoIterator<Item = String>, now: Instant) {
        if !self.enabled {
            return;
        }
        for line in lines {
            self.last_output = Some(now);
            self.arrivals.push_back(now);
            while self
                .arrivals
                .front()
                .is_some_and(|t| now.duration_since(*t) > FLOOD_WINDOW)
            {
                self.arrivals.pop_front();
            }
            match &mut self.flood {
                Some(count) => *count += 1,
                None if self.arrivals.len() > FLOOD_LINES => {
                    // Stop reading: what was waiting is counted with the rest.
                    self.flood = Some(self.pending.len() + 1);
                    self.pending.clear();
                }
                None => {
                    if !line.trim().is_empty() {
                        self.pending.push(line);
                    }
                }
            }
        }
    }

    /// Called on a timer (and after output): returns what to announce now, if anything.
    pub fn poll(&mut self, now: Instant) -> Option<Announcement> {
        if !self.enabled {
            return None;
        }
        let gap_ok = self
            .last_announcement
            .is_none_or(|t| now.duration_since(t) >= MIN_GAP);
        if let Some(count) = self.flood {
            let quiet = self
                .last_output
                .is_none_or(|t| now.duration_since(t) >= QUIET);
            if quiet && gap_ok {
                self.flood = None;
                self.arrivals.clear();
                self.last_announcement = Some(now);
                return Some(Announcement::Summary(count));
            }
            return None;
        }
        if gap_ok && !self.pending.is_empty() {
            self.last_announcement = Some(now);
            return Some(Announcement::Lines(std::mem::take(&mut self.pending)));
        }
        None
    }
}
