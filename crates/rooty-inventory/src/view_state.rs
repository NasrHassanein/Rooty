//! How the overview is shown (data-model.md `ViewState`; FR-008, FR-008a, FR-010).

use std::collections::BTreeSet;

use crate::grouping::GroupKey;
use crate::tag::rename_persisted;
use rooty_settings::settings::{ColumnId, ColumnLayout, Grouping, SortKey, ViewMode, ViewSettings};

/// Metric columns: shown only when metrics are on for a visible host.
pub const METRIC_COLUMNS: [ColumnId; 6] = [
    ColumnId::Cpu,
    ColumnId::Memory,
    ColumnId::Disk,
    ColumnId::Load,
    ColumnId::Uptime,
    ColumnId::Updated,
];

/// The overview's view state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewState {
    /// Cards or list.
    pub view_mode: ViewMode,
    /// Grouping.
    pub grouping: Grouping,
    /// Chosen sort key.
    pub sort: SortKey,
    /// Reverse order.
    pub sort_descending: bool,
    /// Active column layout name.
    pub active_column_layout: String,
    /// Collapsed group keys.
    pub collapsed_groups: BTreeSet<String>,
    /// Search text (not saved).
    pub search_query: String,
}

impl ViewState {
    /// From saved settings.
    #[must_use]
    pub fn from_settings(v: &ViewSettings) -> Self {
        Self {
            view_mode: v.mode,
            grouping: v.grouping,
            sort: v.sort,
            sort_descending: v.sort_descending,
            active_column_layout: v.active_column_layout.clone(),
            collapsed_groups: v.collapsed_groups.iter().cloned().collect(),
            search_query: String::new(),
        }
    }

    /// Writes the saved parts back (everything except the search text).
    pub fn to_settings(&self, v: &mut ViewSettings) {
        v.mode = self.view_mode;
        v.grouping = self.grouping;
        v.sort = self.sort;
        v.sort_descending = self.sort_descending;
        v.active_column_layout
            .clone_from(&self.active_column_layout);
        v.collapsed_groups = self.collapsed_groups.iter().cloned().collect();
    }

    /// Whether the group is collapsed.
    #[must_use]
    pub fn is_collapsed(&self, key: &GroupKey) -> bool {
        self.collapsed_groups.contains(&key.persisted())
    }

    /// Collapses or expands a group; returns whether it is now collapsed (FR-014).
    pub fn toggle_group(&mut self, key: &GroupKey) -> bool {
        let k = key.persisted();
        if self.collapsed_groups.remove(&k) {
            false
        } else {
            self.collapsed_groups.insert(k);
            true
        }
    }

    /// A tag was renamed (`to = Some`) or deleted: its collapsed state follows (FR-013b).
    pub fn rename_tag(&mut self, from: &str, to: Option<&str>) {
        let mut keys: Vec<String> = std::mem::take(&mut self.collapsed_groups)
            .into_iter()
            .collect();
        rename_persisted(&mut keys, from, to);
        self.collapsed_groups = keys.into_iter().collect();
    }

    /// A column header was activated: sort by it, or reverse if it is already the key.
    pub fn activate_column(&mut self, column: ColumnId) {
        if self.sort == SortKey::Column(column) {
            self.sort_descending = !self.sort_descending;
        } else {
            self.sort = SortKey::Column(column);
            self.sort_descending = false;
        }
    }

    /// The sort key in effect: health needs metrics; columns need list view (and metric
    /// columns need metrics). Anything not allowed falls back to alias.
    #[must_use]
    pub fn effective_sort(&self, metrics_on: bool) -> SortKey {
        match self.sort {
            SortKey::Health if !metrics_on => SortKey::Alias,
            SortKey::Column(_) if self.view_mode != ViewMode::List => SortKey::Alias,
            SortKey::Column(c) if METRIC_COLUMNS.contains(&c) && !metrics_on => SortKey::Alias,
            k => k,
        }
    }

    /// Columns to draw from `layout`: metric columns only when metrics are on.
    #[must_use]
    pub fn visible_columns(layout: &ColumnLayout, metrics_on: bool) -> Vec<ColumnId> {
        layout
            .columns
            .iter()
            .copied()
            .filter(|c| metrics_on || !METRIC_COLUMNS.contains(c))
            .collect()
    }
}
