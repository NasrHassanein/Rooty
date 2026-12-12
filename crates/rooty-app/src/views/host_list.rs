//! The list view: an accessible table (table, column-header, row and cell roles) with
//! sortable, movable and resizable columns (FR-008a). Column changes are reported to the
//! overview, which saves them in the active column layout.

use std::collections::BTreeMap;
use std::rc::Rc;

use gpui::{
    App, Context, IntoElement, ParentElement as _, SharedString, Styled as _, WeakEntity, Window,
    div, px,
};
use gpui_component::ActiveTheme as _;
use gpui_component::menu::PopupMenu;
use gpui_component::table::{Column, ColumnSort, TableDelegate, TableState};
use rooty_inventory::Host;
use rooty_inventory::grouping::GroupKey;
use rooty_settings::settings::{ColumnId, limits};

use crate::i18n::I18n;
use crate::metrics_display::cell_text as metric_cell;
use crate::metrics_hub::Frame;
use crate::views::host_card::{host_key_marker, tags_text};
use crate::views::overview::{OverviewView, group_menu, host_menu};
use rooty_metrics::state::Snapshot;

/// Fluent id of a column's title.
#[must_use]
pub fn column_title_id(c: ColumnId) -> String {
    format!("column-{}", c.as_str())
}

/// Text of one cell. Metric columns are empty for hosts with metrics off; the status cell
/// joins the host-key marker with the metric state (FR-019a).
#[must_use]
pub fn cell_text(
    host: &Host,
    column: ColumnId,
    os_user: &str,
    metrics: &Frame,
    i18n: &I18n,
) -> String {
    let e = &host.effective;
    let snap = metrics.get(&host.id);
    match column {
        ColumnId::Status => [
            host_key_marker(host.host_key_policy, i18n).unwrap_or_default(),
            metric_cell(snap, column, metrics.now, i18n),
        ]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(", "),
        ColumnId::Alias => host.id.clone(),
        ColumnId::Hostname => e.hostname.clone(),
        ColumnId::User => e.user.clone().unwrap_or_else(|| os_user.to_owned()),
        ColumnId::Port => e.port.to_string(),
        ColumnId::Tags => tags_text(host),
        ColumnId::Cpu
        | ColumnId::Memory
        | ColumnId::Disk
        | ColumnId::Load
        | ColumnId::Uptime
        | ColumnId::Updated => metric_cell(snap, column, metrics.now, i18n),
    }
}

/// One table row.
#[derive(Debug, Clone)]
pub enum TableRow {
    /// A group header (FR-011): its text spans the first column.
    Header {
        /// The group.
        key: GroupKey,
        /// The tag's display name (tag groups only), for its menu.
        tag: Option<String>,
        /// Text of the first cell.
        text: SharedString,
        /// What a screen reader says for the row.
        spoken: SharedString,
    },
    /// A host.
    Host {
        /// Host id.
        id: String,
        /// Cells, one per visible column.
        cells: Vec<SharedString>,
    },
}

impl TableRow {
    /// A host row for `columns`.
    #[must_use]
    pub fn host(
        host: &Host,
        columns: &[ColumnId],
        os_user: &str,
        metrics: &Frame,
        i18n: &I18n,
    ) -> Self {
        Self::Host {
            id: host.id.clone(),
            cells: columns
                .iter()
                .map(|c| SharedString::from(cell_text(host, *c, os_user, metrics, i18n)))
                .collect(),
        }
    }
}

/// Table rows and columns for the current view.
pub struct HostTable {
    overview: WeakEntity<OverviewView>,
    i18n: Rc<I18n>,
    columns: Vec<ColumnId>,
    widths: BTreeMap<ColumnId, u32>,
    sort: Option<(ColumnId, bool)>,
    rows: Vec<TableRow>,
    empty: SharedString,
}

impl HostTable {
    /// An empty table reporting to `overview`.
    #[must_use]
    pub fn new(overview: WeakEntity<OverviewView>, i18n: Rc<I18n>) -> Self {
        Self {
            overview,
            i18n,
            columns: Vec::new(),
            widths: BTreeMap::new(),
            sort: None,
            rows: Vec::new(),
            empty: SharedString::default(),
        }
    }

    /// Replaces the content; the caller then refreshes the table state.
    pub fn set(
        &mut self,
        rows: Vec<TableRow>,
        columns: Vec<ColumnId>,
        widths: BTreeMap<ColumnId, u32>,
        sort: Option<(ColumnId, bool)>,
        empty: SharedString,
    ) {
        self.rows = rows;
        self.columns = columns;
        self.widths = widths;
        self.sort = sort;
        self.empty = empty;
    }

    /// The row at `ix`.
    #[must_use]
    pub fn row(&self, ix: usize) -> Option<&TableRow> {
        self.rows.get(ix)
    }

    /// Visible columns, in order.
    #[must_use]
    pub fn columns(&self) -> &[ColumnId] {
        &self.columns
    }
}

impl TableDelegate for HostTable {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let id = self.columns[col_ix];
        let lo = *limits::COLUMN_WIDTH.start();
        let hi = *limits::COLUMN_WIDTH.end();
        #[allow(clippy::cast_precision_loss)] // 40..=800
        let mut col = Column::new(id.as_str(), self.i18n.tr(&column_title_id(id), &[]))
            .min_width(px(lo as f32))
            .max_width(px(hi as f32))
            .resizable(true)
            .movable(id != ColumnId::Alias);
        if let Some(w) = self.widths.get(&id) {
            #[allow(clippy::cast_precision_loss)] // 40..=800
            let w = *w as f32;
            col = col.width(px(w));
        }
        col = match self.sort {
            Some((c, false)) if c == id => col.ascending(),
            Some((c, true)) if c == id => col.descending(),
            _ => col.sortable(),
        };
        if id == ColumnId::Port {
            col = col.text_right();
        }
        col
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let column = self.columns[col_ix];
        let overview = self.overview.clone();
        // The overview refreshes this table, which must not happen inside the table's update.
        cx.defer(move |cx| {
            let _ = overview.update(cx, |o, cx| o.sort_by_column(column, sort, cx));
        });
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        match &self.rows[row_ix] {
            TableRow::Header { text, .. } if col_ix == 0 => div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .child(text.clone()),
            TableRow::Header { .. } => div(),
            TableRow::Host { cells, .. } => div().truncate().child(cells[col_ix].clone()),
        }
    }

    fn cell_label(&self, row_ix: usize, col_ix: usize, _: &App) -> Option<SharedString> {
        match self.rows.get(row_ix)? {
            TableRow::Header { text, .. } => (col_ix == 0).then(|| text.clone()),
            TableRow::Host { cells, .. } => cells.get(col_ix).cloned(),
        }
    }

    fn row_label(&self, row_ix: usize, cx: &App) -> Option<SharedString> {
        match self.rows.get(row_ix)? {
            TableRow::Header { spoken, .. } => Some(spoken.clone()),
            TableRow::Host { cells, .. } => {
                let _ = cx;
                let text: Vec<&str> = cells
                    .iter()
                    .map(SharedString::as_ref)
                    .filter(|t| !t.is_empty())
                    .collect();
                (!text.is_empty()).then(|| SharedString::from(text.join(", ")))
            }
        }
    }

    fn context_menu(
        &mut self,
        row_ix: usize,
        menu: PopupMenu,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> PopupMenu {
        let Some(overview) = self.overview.upgrade() else {
            return menu;
        };
        let (metrics, key_changed) = {
            let o = overview.read(cx);
            let changed = match self.rows.get(row_ix) {
                Some(TableRow::Host { id, .. }) => o
                    .model()
                    .metrics()
                    .get(id)
                    .is_some_and(Snapshot::probes_paused),
                _ => false,
            };
            (o.metrics_settings(), changed)
        };
        match self.rows.get(row_ix) {
            Some(TableRow::Host { id, .. }) => host_menu(
                menu,
                &self.overview,
                id.clone(),
                &metrics,
                key_changed,
                &self.i18n,
            ),
            Some(TableRow::Header { key, tag, .. }) => {
                group_menu(menu, &self.overview, key, tag.clone(), &metrics, &self.i18n)
            }
            None => menu,
        }
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .p_4()
            .text_color(cx.theme().muted_foreground)
            .child(self.empty.clone())
    }
}
