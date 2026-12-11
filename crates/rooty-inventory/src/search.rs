//! Fuzzy host search with tiered ranking (FR-009; research R17).
//!
//! The query is lower-cased and split on spaces; a host matches when every word is an
//! in-order subsequence of its alias, host name, user, or one of its tags. Ranking: exact
//! alias, then alias prefix, then the rest by closeness (`nucleo-matcher`); ties go to the
//! most recently connected host, then alias.

use std::cmp::Reverse;

use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::host::Host;

/// Lower-case search fields of one host, computed once per inventory.
#[derive(Debug, Clone)]
struct Entry {
    aliases: Vec<String>,
    fields: Vec<String>,
    sort_alias: String,
}

/// Search index over a host list.
pub struct SearchIndex {
    entries: Vec<Entry>,
    matcher: Matcher,
}

impl std::fmt::Debug for SearchIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchIndex")
            .field("hosts", &self.entries.len())
            .finish_non_exhaustive()
    }
}

/// `true` when the characters of `needle` appear in `hay` in order.
#[must_use]
pub fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut hay = hay.chars();
    needle.chars().all(|c| hay.any(|h| h == c))
}

/// Rank tier of a match; lower is better.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// The query equals an alias.
    ExactAlias,
    /// An alias starts with the query.
    AliasPrefix,
    /// Any other match.
    Other,
}

/// Sort key of one match: tier, closeness (higher first), recency (newer first), position.
type Hit = (Tier, Reverse<u32>, Reverse<Option<u64>>, usize);

fn tier_of(e: &Entry, q: &String) -> Tier {
    if e.aliases.contains(q) {
        Tier::ExactAlias
    } else if e.aliases.iter().any(|a| a.starts_with(q.as_str())) {
        Tier::AliasPrefix
    } else {
        Tier::Other
    }
}

impl SearchIndex {
    /// Indexes `hosts`; results refer to positions in this slice.
    #[must_use]
    pub fn new(hosts: &[Host]) -> Self {
        let entries = hosts
            .iter()
            .map(|h| {
                let aliases: Vec<String> = h.aliases.iter().map(|a| a.to_lowercase()).collect();
                let mut fields = aliases.clone();
                fields.push(h.effective.hostname.to_lowercase());
                if let Some(u) = &h.effective.user {
                    fields.push(u.to_lowercase());
                }
                fields.extend(h.tags.iter().map(|t| t.key.clone()));
                Entry {
                    sort_alias: h.id.to_lowercase(),
                    aliases,
                    fields,
                }
            })
            .collect();
        Self {
            entries,
            matcher: Matcher::new(Config::DEFAULT),
        }
    }

    /// Positions of matching hosts, best first. `recency(i)` gives a larger value for a
    /// more recent connection (or `None` if never). An empty query returns `None`: show
    /// everything in the normal sort order.
    pub fn search(
        &mut self,
        query: &str,
        recency: impl Fn(usize) -> Option<u64>,
    ) -> Option<Vec<usize>> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return None;
        }
        let words: Vec<&str> = q.split_whitespace().collect();
        let pattern = Pattern::parse(&q, CaseMatching::Ignore, Normalization::Smart);
        let mut buf = Vec::new();
        let mut hits: Vec<Hit> = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if !words
                .iter()
                .all(|w| e.fields.iter().any(|f| is_subsequence(w, f)))
            {
                continue;
            }
            let tier = tier_of(e, &q);
            let score = if tier == Tier::Other {
                e.fields
                    .iter()
                    .filter_map(|f| pattern.score(Utf32Str::new(f, &mut buf), &mut self.matcher))
                    .max()
                    .unwrap_or(0)
            } else {
                0
            };
            hits.push((tier, Reverse(score), Reverse(recency(i)), i));
        }
        hits.sort_by(|a, b| {
            (a.0, a.1, a.2).cmp(&(b.0, b.1, b.2)).then_with(|| {
                self.entries[a.3]
                    .sort_alias
                    .cmp(&self.entries[b.3].sort_alias)
            })
        });
        Some(hits.into_iter().map(|h| h.3).collect())
    }

    /// The tier of host `i` for `query`, or `None` if it does not match (for tests and the
    /// switcher's display).
    #[must_use]
    pub fn tier(&self, i: usize, query: &str) -> Option<Tier> {
        let q = query.trim().to_lowercase();
        let e = self.entries.get(i)?;
        if !q
            .split_whitespace()
            .all(|w| e.fields.iter().any(|f| is_subsequence(w, f)))
        {
            return None;
        }
        Some(tier_of(e, &q))
    }
}
