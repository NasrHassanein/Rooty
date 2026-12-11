//! The quick host switcher's model (FR-009, FR-010a): one ranked list using the same matcher
//! as the overview search. With no text, the most recently connected hosts come first.

use std::collections::HashMap;

use rooty_inventory::Host;
use rooty_inventory::search::SearchIndex;

/// Switcher state.
pub struct Switcher {
    ids: Vec<String>,
    index: SearchIndex,
    recency: HashMap<String, u64>,
    results: Vec<usize>,
    selected: usize,
}

impl std::fmt::Debug for Switcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Switcher")
            .field("results", &self.results.len())
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

impl Switcher {
    /// Opens over `hosts`; `recency` maps alias to last connection (larger = newer).
    #[must_use]
    pub fn new(hosts: &[Host], recency: HashMap<String, u64>) -> Self {
        let mut me = Self {
            ids: hosts.iter().map(|h| h.id.clone()).collect(),
            index: SearchIndex::new(hosts),
            recency,
            results: Vec::new(),
            selected: 0,
        };
        me.set_query("");
        me
    }

    /// New search text; the selection goes back to the best match.
    pub fn set_query(&mut self, query: &str) {
        let (ids, recency) = (&self.ids, &self.recency);
        self.results = self
            .index
            .search(query, |i| recency.get(&ids[i]).copied())
            .unwrap_or_else(|| {
                let mut all: Vec<usize> = (0..ids.len()).collect();
                all.sort_by(|&a, &b| {
                    let r = |i: usize| recency.get(&ids[i]).copied();
                    r(b).cmp(&r(a))
                        .then_with(|| ids[a].to_lowercase().cmp(&ids[b].to_lowercase()))
                });
                all
            });
        self.selected = 0;
    }

    /// Host ids in result order.
    #[must_use]
    pub fn results(&self) -> Vec<&str> {
        self.results.iter().map(|&i| self.ids[i].as_str()).collect()
    }

    /// Position of the selected result.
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
        let n_i = isize::try_from(n).unwrap_or(isize::MAX);
        let next = (isize::try_from(self.selected).unwrap_or(0) + delta).rem_euclid(n_i);
        self.selected = usize::try_from(next).unwrap_or(0);
    }

    /// Selects a result directly (mouse).
    pub fn select(&mut self, position: usize) {
        if position < self.results.len() {
            self.selected = position;
        }
    }

    /// The host to connect to, if any result is selected.
    #[must_use]
    pub fn confirm(&self) -> Option<&str> {
        self.results
            .get(self.selected)
            .map(|&i| self.ids[i].as_str())
    }
}
