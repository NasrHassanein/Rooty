//! Open tabs remembered across exits and crashes (FR-017d, FR-017h; data-model.md
//! `TabLayout`). `session-layout.toml` in the state folder holds host aliases only. It is
//! written on every tab open, close and reorder, so a crash loses nothing.

use std::time::SystemTime;

use rooty_fsutil::time::{parse_rfc3339, rfc3339};
use toml::{Table, Value};

/// File name in the state folder.
pub const FILE_NAME: &str = "session-layout.toml";
/// Supported `schema_version`.
pub const SCHEMA_VERSION: u32 = 1;

/// One open tab as the layout sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenTab {
    /// Host alias.
    pub host: String,
    /// Whether the alias is still in the config: tabs without it are not saved (FR-017h).
    pub host_in_config: bool,
}

/// The saved layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TabLayout {
    /// When it was written (`None` if never).
    pub saved_at: Option<SystemTime>,
    /// Host aliases, in tab order.
    pub tabs: Vec<String>,
    /// The active tab, `0 ≤ active_index < tabs.len()`, or 0 when empty.
    pub active_index: usize,
}

impl TabLayout {
    /// The layout to save for the open tabs. Tabs whose host left the config are dropped,
    /// and the active index follows the active tab (or its nearest kept neighbour before it).
    #[must_use]
    pub fn from_open(open: &[OpenTab], active: usize, now: SystemTime) -> Self {
        let tabs: Vec<String> = open
            .iter()
            .filter(|t| t.host_in_config)
            .map(|t| t.host.clone())
            .collect();
        let kept_before = open
            .iter()
            .take(active)
            .filter(|t| t.host_in_config)
            .count();
        let active_kept = open.get(active).is_some_and(|t| t.host_in_config);
        let active_index = if tabs.is_empty() {
            0
        } else if active_kept {
            kept_before
        } else {
            kept_before.saturating_sub(1).min(tabs.len() - 1)
        };
        Self {
            saved_at: Some(now),
            tabs,
            active_index,
        }
    }

    /// Reads a loaded table (without `schema_version`); invalid entries are skipped and an
    /// out-of-range index becomes 0.
    #[must_use]
    pub fn from_table(table: &Table) -> Self {
        let tabs: Vec<String> = table
            .get("tabs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|t| t.get("host").and_then(Value::as_str))
            .filter(|h| !h.is_empty())
            .map(str::to_owned)
            .collect();
        let active_index = table
            .get("active_index")
            .and_then(Value::as_integer)
            .and_then(|i| usize::try_from(i).ok())
            .filter(|&i| i < tabs.len())
            .unwrap_or(0);
        let saved_at = table
            .get("saved_at")
            .and_then(Value::as_str)
            .and_then(parse_rfc3339);
        Self {
            saved_at,
            tabs,
            active_index,
        }
    }

    /// The table to save (without `schema_version`).
    #[must_use]
    pub fn to_table(&self) -> Table {
        let mut t = Table::new();
        if let Some(at) = self.saved_at {
            t.insert("saved_at".into(), rfc3339(at).into());
        }
        t.insert(
            "active_index".into(),
            i64::try_from(self.active_index).unwrap_or(0).into(),
        );
        let tabs = self
            .tabs
            .iter()
            .map(|h| {
                let mut e = Table::new();
                e.insert("host".into(), h.clone().into());
                Value::Table(e)
            })
            .collect();
        t.insert("tabs".into(), Value::Array(tabs));
        t
    }

    /// What the restore offer shows, given which aliases are in the config now.
    #[must_use]
    pub fn restore_plan(&self, in_config: &dyn Fn(&str) -> bool) -> RestorePlan {
        let mut plan = RestorePlan {
            reopen: Vec::new(),
            skipped: Vec::new(),
            active: 0,
        };
        let mut active = None;
        for (i, host) in self.tabs.iter().enumerate() {
            if in_config(host) {
                if active.is_none() && i >= self.active_index {
                    active = Some(plan.reopen.len());
                }
                plan.reopen.push(host.clone());
            } else {
                plan.skipped.push(host.clone());
            }
        }
        plan.active = active.unwrap_or(plan.reopen.len().saturating_sub(1));
        plan
    }
}

/// The restore offer's content (FR-017d).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestorePlan {
    /// Hosts to reopen, in order (each as a new session).
    pub reopen: Vec<String>,
    /// Hosts no longer in the config, listed as skipped.
    pub skipped: Vec<String>,
    /// Which reopened tab becomes active.
    pub active: usize,
}

impl RestorePlan {
    /// Whether there is anything to offer.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.reopen.is_empty() && self.skipped.is_empty()
    }
}
