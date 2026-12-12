//! The host overview's view-model (FR-006, FR-008, FR-008a, FR-009, FR-010, FR-037): which
//! hosts are visible in which order, empty states, the problems panel and the "Large config"
//! label. The GPUI views in [`crate::views`] draw it; everything here runs without a window.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rooty_inventory::grouping::group;
use rooty_inventory::search::SearchIndex;
use rooty_inventory::sort::{SortInputs, sort_hosts};
use rooty_inventory::view_state::ViewState;
use rooty_inventory::{Host, Inventory};
use rooty_settings::settings::{SortKey, ViewMode};
use rooty_sshconfig::Severity;

use crate::config_watch::{Loaded, comparable};
use crate::group_header::{Entry, entries};
use crate::metrics_hub::Frame;

/// Above this many hosts the overview shows the "Large config" label (FR-037).
pub const LARGE_CONFIG: usize = 5_000;

/// What to show instead of hosts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmptyState {
    /// The config has not been read yet.
    Loading,
    /// The config file does not exist: say where Rooty looked.
    NoConfig {
        /// The file Rooty looked for.
        path: PathBuf,
    },
    /// The file exists but defines no concrete hosts.
    NoHosts {
        /// The file read.
        path: PathBuf,
    },
    /// The search matches nothing.
    NoMatches,
}

/// One line of the problems panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemRow {
    /// File, shown with `~` for the home folder.
    pub file: String,
    /// 1-based line, 0 when the problem is about the whole file.
    pub line: usize,
    /// Warning or error.
    pub severity: Severity,
    /// Fluent message id.
    pub message_id: &'static str,
    /// Fluent arguments.
    pub args: Vec<(&'static str, String)>,
}

/// `path` with the home folder shown as `~`. Paths are compared in canonical form, and the
/// Windows verbatim prefix (`\\?\`) is not shown.
#[must_use]
pub fn display_path(path: &Path, home: &Path) -> String {
    let tilde = |rest: &Path| {
        if rest.as_os_str().is_empty() {
            "~".to_owned()
        } else {
            format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display())
        }
    };
    if let Ok(rest) = path.strip_prefix(home) {
        return tilde(rest);
    }
    if let Ok(rest) = comparable(path).strip_prefix(comparable(home)) {
        return tilde(rest);
    }
    let text = path.display().to_string();
    text.strip_prefix(VERBATIM)
        .map_or(text.clone(), str::to_owned)
}

/// Windows' verbatim path prefix, as produced by canonicalizing.
const VERBATIM: &str = r"\\?\";

/// The overview's state.
pub struct OverviewModel {
    config_path: PathBuf,
    home: PathBuf,
    loaded: Option<Loaded>,
    index: Option<SearchIndex>,
    view: ViewState,
    visible: Vec<usize>,
    entries: Vec<Entry>,
    last_connected: HashMap<String, u64>,
    metrics: Frame,
}

impl std::fmt::Debug for OverviewModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OverviewModel")
            .field("config_path", &self.config_path)
            .field("visible", &self.visible.len())
            .finish_non_exhaustive()
    }
}

impl OverviewModel {
    /// A model waiting for the config at `config_path`.
    #[must_use]
    pub fn new(view: ViewState, config_path: PathBuf, home: PathBuf) -> Self {
        Self {
            config_path,
            home,
            loaded: None,
            index: None,
            view,
            visible: Vec::new(),
            entries: Vec::new(),
            last_connected: HashMap::new(),
            metrics: Frame::default(),
        }
    }

    /// A freshly read config.
    pub fn set_loaded(&mut self, loaded: Loaded) {
        self.index = Some(SearchIndex::new(&loaded.inventory.hosts));
        self.loaded = Some(loaded);
        self.refresh();
    }

    /// The config file in use.
    #[must_use]
    pub fn config_path(&self) -> &Path {
        &self.config_path
    }

    /// Switches to another config file; the caller reloads.
    pub fn set_config_path(&mut self, path: PathBuf) {
        self.config_path = path;
        self.loaded = None;
        self.index = None;
        self.visible.clear();
        self.entries.clear();
    }

    /// The read config, once loaded.
    #[must_use]
    pub fn loaded(&self) -> Option<&Loaded> {
        self.loaded.as_ref()
    }

    /// The inventory, once loaded.
    #[must_use]
    pub fn inventory(&self) -> Option<&Inventory> {
        self.loaded.as_ref().map(|l| &l.inventory)
    }

    /// When each alias was last connected to (larger = more recent); ranks search ties.
    pub fn set_last_connected(&mut self, recency: HashMap<String, u64>) {
        self.last_connected = recency;
        self.refresh();
    }

    /// View settings (saved by the caller when they change).
    #[must_use]
    pub fn view(&self) -> &ViewState {
        &self.view
    }

    /// Changes the view settings and recomputes the visible hosts. Returns whether a saved
    /// setting changed (the search text is not saved).
    pub fn update_view(&mut self, change: impl FnOnce(&mut ViewState)) -> bool {
        let saved = |v: &ViewState| ViewState {
            search_query: String::new(),
            ..v.clone()
        };
        let before = self.view.clone();
        change(&mut self.view);
        if before == self.view {
            return false;
        }
        self.refresh();
        saved(&before) != saved(&self.view)
    }

    /// Search text; results update as the user types (FR-009).
    pub fn set_query(&mut self, query: &str) {
        self.update_view(|v| query.clone_into(&mut v.search_query));
    }

    /// Takes the latest metrics. Returns whether the display order may have changed (the sort
    /// depends on them), so the caller rebuilds its rows.
    pub fn set_metrics(&mut self, frame: Frame) -> bool {
        let was_on = !self.metrics.snapshots.is_empty();
        self.metrics = frame;
        let is_on = !self.metrics.snapshots.is_empty();
        let sorted_by_metrics = matches!(self.view.sort, SortKey::Health | SortKey::Column(_))
            && self.view.effective_sort(true) != self.view.effective_sort(false);
        if sorted_by_metrics || was_on != is_on {
            self.refresh();
            return true;
        }
        false
    }

    /// The metrics shown now.
    #[must_use]
    pub fn metrics(&self) -> &Frame {
        &self.metrics
    }

    /// Whether metrics are on for any visible host: metric columns and sort keys exist only
    /// then (FR-008a, FR-010).
    #[must_use]
    pub fn metrics_on(&self) -> bool {
        self.visible().iter().any(|h| self.metrics.is_on(&h.id))
    }

    /// Visible hosts, in display order.
    #[must_use]
    pub fn visible(&self) -> Vec<&Host> {
        self.inventory().map_or_else(Vec::new, |inv| {
            self.visible.iter().map(|&i| &inv.hosts[i]).collect()
        })
    }

    /// Headers and hosts in display order (FR-011); without grouping, the visible hosts.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The host shown by entry `entry`, if it is a host.
    #[must_use]
    pub fn entry_host(&self, entry: usize) -> Option<&Host> {
        match self.entries.get(entry)? {
            Entry::Host { visible, .. } => {
                let inv = self.inventory()?;
                inv.hosts.get(*self.visible.get(*visible)?)
            }
            Entry::Header(_) => None,
        }
    }

    /// Recomputes the visible hosts and the grouped entries.
    fn refresh(&mut self) {
        self.refresh_visible();
        let Some(inv) = self.inventory() else {
            self.entries.clear();
            return;
        };
        let shown: Vec<&Host> = self.visible.iter().map(|&i| &inv.hosts[i]).collect();
        let ids: Vec<&str> = shown.iter().map(|h| h.id.as_str()).collect();
        let groups = group(inv, &shown, self.view.grouping);
        self.entries = entries(&groups, &ids, &self.view);
    }

    fn refresh_visible(&mut self) {
        let (Some(loaded), Some(index)) = (&self.loaded, &mut self.index) else {
            self.visible.clear();
            return;
        };
        let hosts = &loaded.inventory.hosts;
        let recency = &self.last_connected;
        let metrics = &self.metrics;
        let searched = index.search(&self.view.search_query, |i| {
            recency.get(&hosts[i].id).copied()
        });
        self.visible = searched.unwrap_or_else(|| {
            let mut order: Vec<usize> = (0..hosts.len()).collect();
            let key = self.view.effective_sort(!metrics.snapshots.is_empty());
            sort_hosts(
                hosts,
                &mut order,
                key,
                self.view.sort_descending,
                &SortInputs {
                    health: &|h| metrics.health(&h.id),
                    metric: &|h, c| metrics.metric(&h.id, c),
                },
            );
            order
        });
    }

    /// What to show instead of hosts, if anything.
    #[must_use]
    pub fn empty_state(&self) -> Option<EmptyState> {
        let Some(loaded) = &self.loaded else {
            return Some(EmptyState::Loading);
        };
        if loaded.set.sources.is_empty() && loaded.set.root_error.is_none() {
            return Some(EmptyState::NoConfig {
                path: self.config_path.clone(),
            });
        }
        if loaded.inventory.hosts.is_empty() {
            return Some(EmptyState::NoHosts {
                path: self.config_path.clone(),
            });
        }
        self.visible.is_empty().then_some(EmptyState::NoMatches)
    }

    /// Whether to show the "Large config — Rooty may be slow" label.
    #[must_use]
    pub fn is_large(&self) -> bool {
        self.inventory()
            .is_some_and(|i| i.hosts.len() > LARGE_CONFIG)
    }

    /// Problems for the panel, by file then line; a root that could not be read comes first.
    #[must_use]
    pub fn problems(&self) -> Vec<ProblemRow> {
        let Some(loaded) = &self.loaded else {
            return Vec::new();
        };
        let mut rows: Vec<ProblemRow> = loaded
            .inventory
            .problems
            .iter()
            .map(|p| ProblemRow {
                file: display_path(&p.path, &self.home),
                line: p.line_number,
                severity: p.severity,
                message_id: p.message_id,
                args: p.args.clone(),
            })
            .collect();
        rows.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
        if let Some(reason) = &loaded.set.root_error {
            rows.insert(
                0,
                ProblemRow {
                    file: display_path(&self.config_path, &self.home),
                    line: 0,
                    severity: Severity::Error,
                    message_id: "problem-config-unreadable",
                    args: vec![("reason", reason.clone())],
                },
            );
        }
        rows
    }

    /// Whether the list view is active.
    #[must_use]
    pub fn is_list(&self) -> bool {
        self.view.view_mode == ViewMode::List
    }
}

/// Applies a drag in the table (positions among the visible columns) to the layout, which
/// may also hold hidden columns.
pub fn move_visible_column(
    layout: &mut rooty_settings::settings::ColumnLayout,
    visible: &[rooty_settings::settings::ColumnId],
    from: usize,
    to: usize,
) {
    let (Some(&moved), Some(&target)) = (visible.get(from), visible.get(to)) else {
        return;
    };
    let Some(target_pos) = layout.columns.iter().position(|c| *c == target) else {
        return;
    };
    // After removing the moved column, inserting at the target's old position lands right
    // of the target when moving right and left of it when moving left.
    layout.move_column(moved, target_pos);
}
