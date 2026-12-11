//! The command palette's state: lists actions with their current shortcuts, filters them by
//! fuzzy match, and runs the chosen one (contracts/keyboard-shortcuts.md
//! `command_palette::Toggle`). The GPUI view only draws this.

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

/// One action in the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Action id to dispatch.
    pub action: &'static str,
    /// Translated title shown and matched.
    pub title: String,
    /// The current shortcut, as shown (after user remapping).
    pub shortcut: Option<String>,
    /// Whether the action can run in the current context; others are shown disabled.
    pub available: bool,
}

/// Palette state.
pub struct Palette {
    entries: Vec<Entry>,
    query: String,
    results: Vec<usize>,
    selected: usize,
    matcher: Matcher,
}

impl std::fmt::Debug for Palette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Palette")
            .field("query", &self.query)
            .field("results", &self.results)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

impl Palette {
    /// Opens the palette over `entries` with an empty query (all entries, in order).
    #[must_use]
    pub fn new(entries: Vec<Entry>) -> Self {
        let results = (0..entries.len()).collect();
        Self {
            entries,
            query: String::new(),
            results,
            selected: 0,
            matcher: Matcher::new(Config::DEFAULT),
        }
    }

    /// The text typed so far.
    #[must_use]
    pub fn query(&self) -> &str {
        &self.query
    }

    /// Replaces the query and re-filters: best match first, ties in registry order. The
    /// selection moves to the first result.
    pub fn set_query(&mut self, query: &str) {
        query.clone_into(&mut self.query);
        self.selected = 0;
        if query.trim().is_empty() {
            self.results = (0..self.entries.len()).collect();
            return;
        }
        let pattern = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
        let mut buf = Vec::new();
        let mut scored: Vec<(usize, u32)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| {
                pattern
                    .score(Utf32Str::new(&e.title, &mut buf), &mut self.matcher)
                    .map(|s| (i, s))
            })
            .collect();
        scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        self.results = scored.into_iter().map(|(i, _)| i).collect();
    }

    /// Matching entries in display order.
    #[must_use]
    pub fn results(&self) -> Vec<&Entry> {
        self.results.iter().map(|i| &self.entries[*i]).collect()
    }

    /// Index of the selected result.
    #[must_use]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Moves the selection by `delta`, wrapping around.
    pub fn move_selection(&mut self, delta: isize) {
        let n = self.results.len();
        if n == 0 {
            return;
        }
        let n = isize::try_from(n).unwrap_or(isize::MAX);
        let cur = isize::try_from(self.selected).unwrap_or(0);
        self.selected = usize::try_from((cur + delta).rem_euclid(n)).unwrap_or(0);
    }

    /// Confirms the selected result: returns its action if it is available, `None` if the
    /// list is empty or the action is unavailable (the palette stays open).
    #[must_use]
    pub fn confirm(&self) -> Option<&'static str> {
        let entry = &self.entries[*self.results.get(self.selected)?];
        entry.available.then_some(entry.action)
    }
}
