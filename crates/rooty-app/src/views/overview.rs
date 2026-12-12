//! The host overview (FR-006, FR-008, FR-008a, FR-009, FR-037): toolbar with search, view
//! and sort controls, the problems panel, empty states, and the card grid or list table.
//! State lives in [`OverviewModel`]; saved view settings go to the owner through
//! [`OverviewEvent::Save`].

use std::collections::HashMap;

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ListAlignment, ListState,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window, div, list, px,
};
use gpui_component::{
    ActiveTheme as _, Selectable as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    table::{ColumnSort, DataTable, TableEvent, TableState},
};
use rooty_inventory::grouping::GroupKey;
use rooty_inventory::view_state::ViewState;
use rooty_settings::settings::{ColumnId, Grouping, SortKey, ViewMode, ViewSettings};

use crate::config_watch::Loaded;
use crate::group_header::{Entry, HeaderRow, Item, Nav, layout, navigate};
use crate::i18n::I18n;
use crate::overview::{EmptyState, OverviewModel, ProblemRow, display_path, move_visible_column};
use crate::views::group_header::{self as header_view, HEADER_HEIGHT};
use crate::views::host_card::{self, CARD_HEIGHT, CARD_WIDTH};
use crate::views::host_list::{HostTable, TableRow, column_title_id};

/// What the overview reports to its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverviewEvent {
    /// View settings changed: save these.
    Save(ViewSettings),
    /// The user wants to pick another config file.
    ChooseConfig,
    /// Show this host's details (Alt+Enter).
    OpenDetails(String),
    /// Open a session to this host (Enter, double-click; `hosts::Connect`).
    Connect(String),
    /// Edit this host's tags (FR-013).
    EditTags(String),
    /// Rename this tag on every host (FR-013b).
    RenameTag(String),
    /// Delete this tag from every host (FR-013b).
    DeleteTag(String),
}

/// A context-menu item that sends `event` from the overview.
fn emit_item(label: String, me: &WeakEntity<OverviewView>, event: OverviewEvent) -> PopupMenuItem {
    let me = me.clone();
    PopupMenuItem::new(SharedString::from(label)).on_click(
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let event = event.clone();
            let _ = me.update(cx, |_, cx| cx.emit(event));
        },
    )
}

/// The context menu of a host: connect, details, edit tags.
pub fn host_menu(
    menu: PopupMenu,
    me: &WeakEntity<OverviewView>,
    id: String,
    i18n: &I18n,
) -> PopupMenu {
    menu.item(emit_item(
        i18n.tr("host-menu-connect", &[]),
        me,
        OverviewEvent::Connect(id.clone()),
    ))
    .item(emit_item(
        i18n.tr("host-menu-details", &[]),
        me,
        OverviewEvent::OpenDetails(id.clone()),
    ))
    .item(emit_item(
        i18n.tr("host-menu-edit-tags", &[]),
        me,
        OverviewEvent::EditTags(id),
    ))
}

/// The context menu of a tag group: rename or delete the tag everywhere.
pub fn tag_menu(
    menu: PopupMenu,
    me: &WeakEntity<OverviewView>,
    name: String,
    i18n: &I18n,
) -> PopupMenu {
    menu.item(emit_item(
        i18n.tr("tag-menu-rename", &[]),
        me,
        OverviewEvent::RenameTag(name.clone()),
    ))
    .item(emit_item(
        i18n.tr("tag-menu-delete", &[]),
        me,
        OverviewEvent::DeleteTag(name),
    ))
}

/// Saves the layout dialog's input; `true` closes the dialog.
type SaveFn = dyn Fn(&mut Window, &mut App) -> bool;

/// What the overview starts from.
#[derive(Debug)]
pub struct OverviewSetup {
    /// Saved view settings.
    pub saved: ViewSettings,
    /// The config file to show.
    pub config_path: std::path::PathBuf,
    /// Home folder (paths are shown with `~`).
    pub home: std::path::PathBuf,
    /// The OS user, shown when a host sets no `User`.
    pub os_user: String,
    /// Messages.
    pub i18n: Rc<I18n>,
    /// The overview area's focus handle.
    pub focus: FocusHandle,
}

/// Gap between cards, logical pixels.
const GAP: f32 = 12.0;

/// The overview view.
pub struct OverviewView {
    model: OverviewModel,
    saved: ViewSettings,
    i18n: Rc<I18n>,
    os_user: String,
    home: std::path::PathBuf,
    focus: FocusHandle,
    search: Entity<InputState>,
    table: Entity<TableState<HostTable>>,
    cards_list: ListState,
    card_items: Vec<Item>,
    selected: usize,
    cards_per_row: usize,
    problems_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<OverviewEvent> for OverviewView {}

impl OverviewView {
    /// Builds the overview.
    pub fn new(setup: OverviewSetup, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let OverviewSetup {
            saved,
            config_path,
            home,
            os_user,
            i18n,
            focus,
        } = setup;
        let placeholder = SharedString::from(i18n.tr("overview-search-placeholder", &[]));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let weak = cx.weak_entity();
        let table_i18n = Rc::clone(&i18n);
        let table = cx.new(|cx| {
            TableState::new(HostTable::new(weak, table_i18n), window, cx)
                .col_movable(true)
                .col_resizable(true)
                .sortable(true)
                .row_selectable(true)
        });
        let subscriptions = vec![
            cx.subscribe_in(&search, window, |this: &mut Self, input, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = input.read(cx).value();
                    this.model.set_query(&query);
                    this.selected = 0;
                    this.sync_table(cx);
                    cx.notify();
                }
            }),
            cx.subscribe_in(&table, window, Self::on_table_event),
        ];
        let model = OverviewModel::new(ViewState::from_settings(&saved), config_path, home.clone());
        let mut me = Self {
            model,
            saved,
            i18n,
            os_user,
            home,
            focus,
            search,
            table,
            cards_list: ListState::new(0, ListAlignment::Top, px(400.)),
            card_items: Vec::new(),
            selected: 0,
            cards_per_row: 1,
            problems_open: false,
            _subscriptions: subscriptions,
        };
        me.sync_table(cx);
        me
    }

    /// The model (for the host switcher and details).
    #[must_use]
    pub fn model(&self) -> &OverviewModel {
        &self.model
    }

    /// When each alias was last connected to; ranks search ties (FR-009).
    pub fn set_last_connected(&mut self, recency: HashMap<String, u64>, cx: &mut Context<Self>) {
        self.model.set_last_connected(recency);
        self.sync_table(cx);
        cx.notify();
    }

    /// The OS user shown when a host sets no `User`.
    #[must_use]
    pub fn os_user(&self) -> &str {
        &self.os_user
    }

    /// A freshly read config.
    pub fn set_loaded(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        self.model.set_loaded(loaded);
        self.selected = self
            .selected
            .min(self.model.visible().len().saturating_sub(1));
        self.sync_table(cx);
        cx.notify();
    }

    /// Switches to another config file (the owner reloads).
    pub fn set_config_path(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        self.model.set_config_path(path);
        self.sync_table(cx);
        cx.notify();
    }

    /// Moves keyboard focus into the search box.
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |s, cx| s.focus(window, cx));
    }

    fn change_view(&mut self, change: impl FnOnce(&mut ViewState), cx: &mut Context<Self>) {
        if self.model.update_view(change) {
            self.model.view().to_settings(&mut self.saved);
            cx.emit(OverviewEvent::Save(self.saved.clone()));
        }
        self.sync_table(cx);
        cx.notify();
    }

    fn change_layouts(&mut self, change: impl FnOnce(&mut ViewSettings), cx: &mut Context<Self>) {
        let before = self.saved.clone();
        change(&mut self.saved);
        if self.saved != before {
            let active = self.saved.active_column_layout.clone();
            self.model.update_view(|v| v.active_column_layout = active);
            cx.emit(OverviewEvent::Save(self.saved.clone()));
            self.sync_table(cx);
            cx.notify();
        }
    }

    /// A column header was activated (from the table).
    pub fn sort_by_column(&mut self, column: ColumnId, sort: ColumnSort, cx: &mut Context<Self>) {
        self.change_view(
            |v| match sort {
                ColumnSort::Ascending | ColumnSort::Default
                    if v.sort == SortKey::Column(column) =>
                {
                    v.sort_descending = !v.sort_descending;
                }
                ColumnSort::Ascending | ColumnSort::Default => {
                    v.sort = SortKey::Column(column);
                    v.sort_descending = false;
                }
                ColumnSort::Descending => {
                    v.sort = SortKey::Column(column);
                    v.sort_descending = true;
                }
            },
            cx,
        );
    }

    fn on_table_event(
        &mut self,
        _: &Entity<TableState<HostTable>>,
        event: &TableEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::MoveColumn(from, to) => {
                let visible = self.table.read(cx).delegate().columns().to_vec();
                let (from, to) = (*from, *to);
                self.change_layouts(
                    |s| s.edit_active_layout(|l| move_visible_column(l, &visible, from, to)),
                    cx,
                );
            }
            TableEvent::ColumnWidthsChanged(widths) => {
                let visible = self.table.read(cx).delegate().columns().to_vec();
                let widths: Vec<(ColumnId, f32)> = visible
                    .into_iter()
                    .zip(widths.iter().map(|w| f32::from(*w)))
                    .collect();
                self.change_layouts(
                    |s| {
                        s.edit_active_layout(|l| {
                            for (c, w) in widths {
                                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                                l.set_width(c, Some(w.round().max(0.0) as u32));
                            }
                        });
                    },
                    cx,
                );
            }
            TableEvent::SelectRow(row) | TableEvent::RightClickedRow(Some(row)) => {
                self.selected = *row;
            }
            TableEvent::DoubleClickedRow(row) => self.open(*row, false, cx),
            _ => {}
        }
    }

    /// Enter or double-click: connect; with Alt: details.
    fn open(&mut self, entry: usize, details: bool, cx: &mut Context<Self>) {
        if let Some(header) = self.header(entry) {
            let key = header.key.clone();
            self.toggle_group(&key, cx);
            return;
        }
        if let Some(host) = self.model.entry_host(entry) {
            let id = host.id.clone();
            cx.emit(if details {
                OverviewEvent::OpenDetails(id)
            } else {
                OverviewEvent::Connect(id)
            });
        }
    }

    /// Pushes the visible hosts and columns into the table.
    fn sync_table(&mut self, cx: &mut Context<Self>) {
        let layout = self.saved.active_layout();
        let columns = ViewState::visible_columns(&layout, false);
        let view = self.model.view();
        let sort = match view.effective_sort(false) {
            SortKey::Column(c) => Some((c, view.sort_descending)),
            _ => None,
        };
        let empty = SharedString::from(self.empty_text().unwrap_or_default());
        let rows: Vec<TableRow> = (0..self.model.entries().len())
            .filter_map(|i| self.table_row(i, &columns))
            .collect();
        self.table.update(cx, |t, cx| {
            t.delegate_mut()
                .set(rows, columns, layout.widths.clone(), sort, empty);
            t.refresh(cx);
        });
    }

    fn table_row(&self, entry: usize, columns: &[ColumnId]) -> Option<TableRow> {
        match self.model.entries().get(entry)? {
            Entry::Header(h) => Some(TableRow::Header {
                key: h.key.clone(),
                tag: Self::tag_name(h),
                text: SharedString::from(header_view::cell_text(h, &self.i18n)),
                spoken: SharedString::from(h.spoken(&self.i18n)),
            }),
            Entry::Host { .. } => {
                let host = self.model.entry_host(entry)?;
                Some(TableRow::host(host, columns, &self.os_user, &self.i18n))
            }
        }
    }

    /// The display name of a tag group's tag.
    fn tag_name(h: &HeaderRow) -> Option<String> {
        matches!(h.key, GroupKey::Tag(_)).then(|| h.label.clone())
    }

    fn header(&self, entry: usize) -> Option<&HeaderRow> {
        match self.model.entries().get(entry)? {
            Entry::Header(h) => Some(h),
            Entry::Host { .. } => None,
        }
    }

    /// Collapses or expands a group; the state is saved (FR-014).
    pub fn toggle_group(&mut self, key: &GroupKey, cx: &mut Context<Self>) {
        self.change_view(
            |v| {
                v.toggle_group(key);
            },
            cx,
        );
    }

    /// Next grouping: none → tags → domain → none (`hosts::CycleGrouping`).
    pub fn cycle_grouping(&mut self, cx: &mut Context<Self>) {
        self.selected = 0;
        self.change_view(
            |v| {
                v.grouping = match v.grouping {
                    Grouping::None => Grouping::Tags,
                    Grouping::Tags => Grouping::Domain,
                    Grouping::Domain => Grouping::None,
                };
            },
            cx,
        );
    }

    /// The selected host, if a host (not a header) is selected.
    #[must_use]
    pub fn selected_host(&self) -> Option<String> {
        self.model.entry_host(self.selected).map(|h| h.id.clone())
    }

    /// A tag was renamed or deleted: collapsed state follows it (FR-013b).
    pub fn tag_renamed(&mut self, from: &str, to: Option<&str>, cx: &mut Context<Self>) {
        self.change_view(|v| v.rename_tag(from, to), cx);
    }

    fn empty_text(&self) -> Option<String> {
        let tr = |id: &str, args: &[(&str, String)]| self.i18n.tr_text(id, args);
        Some(match self.model.empty_state()? {
            EmptyState::Loading => tr("overview-loading", &[]),
            EmptyState::NoConfig { path } => tr(
                "empty-no-config",
                &[("path", display_path(&path, &self.home))],
            ),
            EmptyState::NoHosts { path } => tr(
                "empty-no-hosts",
                &[("path", display_path(&path, &self.home))],
            ),
            EmptyState::NoMatches => tr(
                "empty-no-matches",
                &[("query", self.model.view().search_query.clone())],
            ),
        })
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.model.is_list() {
            // The table moves the selection; Enter or Space on a header toggles it.
            if matches!(key, "enter" | "space") && self.header(self.selected).is_some() {
                cx.stop_propagation();
                self.open(self.selected, false, cx);
            }
            return;
        }
        let count = self.model.entries().len();
        if count == 0 {
            return;
        }
        let nav = match key {
            "right" => Nav::Right,
            "left" => Nav::Left,
            "down" => Nav::Down,
            "up" => Nav::Up,
            "home" => Nav::Home,
            "end" => Nav::End,
            "enter" | "space" => {
                if key == "space" && self.header(self.selected).is_none() {
                    return;
                }
                self.open(self.selected, event.keystroke.modifiers.alt, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        let next = navigate(&self.card_items, count, self.selected, nav);
        self.selected = next;
        if let Some(item) = crate::group_header::item_of(&self.card_items, next) {
            self.cards_list.scroll_to_reveal_item(item);
        }
        cx.notify();
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let i18n = &self.i18n;
        let list = self.model.is_list();
        let view_button =
            |id: &'static str, label: &str, mode: ViewMode, cx: &mut Context<Self>| {
                Button::new(id)
                    .label(SharedString::from(label.to_owned()))
                    .ghost()
                    .selected(self.model.view().view_mode == mode)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_view(|v| v.view_mode = mode, cx);
                    }))
            };
        let total = self.model.inventory().map_or(0, |i| i.hosts.len());
        let shown = self.model.visible().len();
        let count = if shown == total {
            i18n.tr_text("overview-count", &[("shown", shown.to_string())])
        } else {
            i18n.tr_text(
                "overview-count-filtered",
                &[("shown", shown.to_string()), ("total", total.to_string())],
            )
        };
        let mut bar = div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .w(px(320.))
                    .child(Input::new(&self.search).cleanable(true)),
            )
            .child(
                div()
                    .id("view-mode")
                    .role(Role::RadioGroup)
                    .flex()
                    .child(view_button(
                        "view-cards",
                        &i18n.tr("overview-view-cards", &[]),
                        ViewMode::Cards,
                        cx,
                    ))
                    .child(view_button(
                        "view-list",
                        &i18n.tr("overview-view-list", &[]),
                        ViewMode::List,
                        cx,
                    )),
            );
        bar = bar.child(self.grouping_menu(cx));
        bar = if list {
            bar.child(self.columns_menu(cx))
        } else {
            bar.child(self.sort_menu(cx))
        };
        bar = bar.child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(count),
        );
        if self.model.is_large() {
            bar = bar.child(
                div()
                    .text_sm()
                    .px_2()
                    .rounded_sm()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(i18n.tr("overview-large-config", &[])),
            );
        }
        bar
    }

    fn grouping_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let me = cx.weak_entity();
        let current = self.model.view().grouping;
        let items: Vec<(SharedString, Grouping)> = [
            ("overview-group-none", Grouping::None),
            ("overview-group-tags", Grouping::Tags),
            ("overview-group-domain", Grouping::Domain),
        ]
        .into_iter()
        .map(|(id, g)| (SharedString::from(self.i18n.tr(id, &[])), g))
        .collect();
        Button::new("group-menu")
            .label(SharedString::from(self.i18n.tr("overview-group", &[])))
            .ghost()
            .dropdown_menu(move |mut menu, _, _| {
                for (label, g) in &items {
                    let (me, g) = (me.clone(), *g);
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(current == g)
                            .on_click(move |_, _, cx| {
                                let _ = me.update(cx, |this, cx| {
                                    this.selected = 0;
                                    this.change_view(|v| v.grouping = g, cx);
                                });
                            }),
                    );
                }
                menu
            })
    }

    fn sort_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let me = cx.weak_entity();
        let current = self.model.view().effective_sort(false);
        let items: Vec<(SharedString, SortKey)> = [
            ("overview-sort-alias", SortKey::Alias),
            ("overview-sort-hostname", SortKey::Hostname),
        ]
        .into_iter()
        .map(|(id, k)| (SharedString::from(self.i18n.tr(id, &[])), k))
        .collect();
        Button::new("sort-menu")
            .label(SharedString::from(self.i18n.tr("overview-sort", &[])))
            .ghost()
            .dropdown_menu(move |mut menu, _, _| {
                for (label, key) in &items {
                    let (me, key) = (me.clone(), *key);
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(current == key)
                            .on_click(move |_, _, cx| {
                                let _ = me.update(cx, |this, cx| {
                                    this.change_view(
                                        |v| {
                                            v.sort = key;
                                            v.sort_descending = false;
                                        },
                                        cx,
                                    );
                                });
                            }),
                    );
                }
                menu
            })
    }

    fn columns_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let me = cx.weak_entity();
        let layout = self.saved.active_layout();
        let columns: Vec<(ColumnId, SharedString, bool)> = ColumnId::ALL
            .iter()
            .filter(|c| !crate::views::overview::is_metric(**c))
            .map(|c| {
                (
                    *c,
                    SharedString::from(self.i18n.tr(&column_title_id(*c), &[])),
                    layout.is_visible(*c),
                )
            })
            .collect();
        let layouts: Vec<String> = self.saved.column_layouts.keys().cloned().collect();
        let active = self.saved.active_column_layout.clone();
        let layouts_title = SharedString::from(self.i18n.tr("layouts", &[]));
        let save_as = SharedString::from(self.i18n.tr("layout-save-as", &[]));
        let delete_label = (active != rooty_settings::settings::DEFAULT_NAME).then(|| {
            SharedString::from(
                self.i18n
                    .tr_text("layout-delete", &[("name", active.clone())]),
            )
        });
        Button::new("columns-menu")
            .label(SharedString::from(self.i18n.tr("overview-columns", &[])))
            .ghost()
            .dropdown_menu(move |mut menu, _, _| {
                for (column, label, visible) in &columns {
                    let (me, column, visible) = (me.clone(), *column, *visible);
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(visible)
                            .disabled(column == ColumnId::Alias)
                            .on_click(move |_, _, cx| {
                                let _ = me.update(cx, |this, cx| {
                                    this.change_layouts(
                                        |s| {
                                            let _ = s.edit_active_layout(|l| {
                                                l.set_visible(column, !visible)
                                            });
                                        },
                                        cx,
                                    );
                                });
                            }),
                    );
                }
                menu = menu.separator().label(layouts_title.clone());
                for name in &layouts {
                    let (me, name2) = (me.clone(), name.clone());
                    menu = menu.item(
                        PopupMenuItem::new(SharedString::from(name.clone()))
                            .checked(*name == active)
                            .on_click(move |_, _, cx| {
                                let _ = me.update(cx, |this, cx| {
                                    this.change_layouts(
                                        |s| {
                                            let _ = s.switch_layout(&name2);
                                        },
                                        cx,
                                    );
                                });
                            }),
                    );
                }
                let me2 = me.clone();
                menu = menu
                    .separator()
                    .item(
                        PopupMenuItem::new(save_as.clone()).on_click(move |_, window, cx| {
                            let _ = me2.update(cx, |this, cx| this.open_save_layout(window, cx));
                        }),
                    );
                if let Some(label) = &delete_label {
                    let (me, active) = (me.clone(), active.clone());
                    menu =
                        menu.item(PopupMenuItem::new(label.clone()).on_click(move |_, _, cx| {
                            let _ = me.update(cx, |this, cx| {
                                this.change_layouts(
                                    |s| {
                                        let _ = s.delete_layout(&active);
                                    },
                                    cx,
                                );
                            });
                        }));
                }
                menu
            })
    }

    fn open_save_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_component::WindowExt as _;
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(SharedString::from(self.i18n.tr("layout-name", &[])))
        });
        let error: Entity<Option<SharedString>> = cx.new(|_| None);
        let me = cx.weak_entity();
        let i18n = Rc::clone(&self.i18n);
        // Saves and returns true to close, or shows why not and returns false.
        let try_save: Rc<SaveFn> = {
            let (input, error) = (input.clone(), error.clone());
            Rc::new(move |_, cx| {
                let name = input.read(cx).value().to_string();
                let result = me.update(cx, |this, cx| {
                    let mut copy = this.saved.clone();
                    let r = copy.save_layout_as(&name, this.saved.active_layout(), false);
                    if r.is_ok() {
                        this.change_layouts(|s| *s = copy, cx);
                    }
                    r
                });
                let Ok(Err(e)) = result else { return true };
                let text = SharedString::from(i18n.tr(e.message_id(), &[]));
                error.update(cx, |v, cx| {
                    *v = Some(text);
                    cx.notify();
                });
                false
            })
        };
        let title = SharedString::from(self.i18n.tr("layout-save-as-title", &[]));
        let save = SharedString::from(self.i18n.tr("layout-save", &[]));
        let cancel = SharedString::from(self.i18n.tr("dialog-cancel", &[]));
        input.update(cx, |s, cx| s.focus(window, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            let mut body = div().flex().flex_col().gap_2().child(Input::new(&input));
            if let Some(e) = error.read(cx).clone() {
                body = body.child(
                    div()
                        .id("layout-error")
                        .role(Role::Alert)
                        .text_sm()
                        .child(e),
                );
            }
            let (on_ok, on_button) = (Rc::clone(&try_save), Rc::clone(&try_save));
            dialog
                .title(title.clone())
                .child(body)
                .button_props(
                    gpui_component::dialog::DialogButtonProps::default()
                        .on_ok(move |_, window, cx| on_ok(window, cx)),
                )
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("layout-cancel")
                                .label(cancel.clone())
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("layout-save")
                                .primary()
                                .label(save.clone())
                                .on_click(move |_, window, cx| {
                                    if on_button(window, cx) {
                                        window.close_dialog(cx);
                                    }
                                }),
                        ),
                )
        });
    }

    fn problems_panel(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let rows = self.model.problems();
        if rows.is_empty() {
            return None;
        }
        let i18n = &self.i18n;
        let title = i18n.tr_text("problems-title", &[("count", rows.len().to_string())]);
        let toggle = i18n.tr(
            if self.problems_open {
                "problems-hide"
            } else {
                "problems-show"
            },
            &[],
        );
        let mut panel = div()
            .id("problems")
            .role(Role::Region)
            .aria_label(SharedString::from(title.clone()))
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(cx.theme().warning)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_sm().child(title))
                    .child(
                        Button::new("problems-toggle")
                            .label(SharedString::from(toggle))
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.problems_open = !this.problems_open;
                                cx.notify();
                            })),
                    ),
            );
        if self.problems_open {
            panel = panel.child(
                div()
                    .id("problems-list")
                    .role(Role::List)
                    .max_h(px(200.))
                    .overflow_y_scroll()
                    .children(
                        rows.iter()
                            .enumerate()
                            .map(|(i, r)| problem_line(i, r, i18n)),
                    ),
            );
        }
        Some(panel)
    }

    fn cards(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width) - 32.0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let per_row = (((width + GAP) / (CARD_WIDTH + GAP)).floor().max(1.0)) as usize;
        self.cards_per_row = per_row;
        let items = layout(self.model.entries(), per_row);
        if items != self.card_items {
            self.cards_list.reset(items.len());
            self.card_items = items;
        }
        list(
            self.cards_list.clone(),
            cx.processor(|this: &mut Self, ix: usize, _, cx| this.card_item(ix, cx)),
        )
        .flex_1()
    }

    fn card_item(&mut self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        match self.card_items.get(ix).cloned() {
            Some(Item::Header(entry)) => self.header_item(entry, cx),
            Some(Item::Cards(range)) => self.card_row(ix, range, cx),
            None => div().into_any_element(),
        }
    }

    fn header_item(&mut self, entry: usize, cx: &mut Context<Self>) -> AnyElement {
        let Some(h) = self.header(entry).cloned() else {
            return div().into_any_element();
        };
        let content = header_view::render(&h, &self.i18n, entry == self.selected, cx);
        let key = h.key.clone();
        let row = div()
            .id(("group", entry))
            .role(Role::Button)
            .aria_expanded(!h.collapsed)
            .aria_level(h.depth + 1)
            .aria_label(SharedString::from(h.spoken(&self.i18n)))
            .h(px(HEADER_HEIGHT + 4.0))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.selected = entry;
                this.toggle_group(&key, cx);
            }))
            .child(content);
        if let Some(name) = Self::tag_name(&h) {
            let (me, i18n) = (cx.weak_entity(), Rc::clone(&self.i18n));
            return row
                .context_menu(move |menu, _, _| tag_menu(menu, &me, name.clone(), &i18n))
                .into_any_element();
        }
        row.into_any_element()
    }

    fn card_row(
        &mut self,
        ix: usize,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let me = cx.weak_entity();
        let mut row = div()
            .id(("card-row", ix))
            .h(px(CARD_HEIGHT + GAP))
            .flex()
            .gap(px(GAP));
        for i in range {
            let Some(host) = self.model.entry_host(i) else {
                continue;
            };
            let id = host.id.clone();
            let card = host_card::render(host, &self.os_user, &self.i18n, i == self.selected, cx);
            let (me, i18n) = (me.clone(), Rc::clone(&self.i18n));
            row = row.child(
                div()
                    .id(("card", i))
                    .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                        this.selected = i;
                        if e.click_count() >= 2 {
                            this.open(i, false, cx);
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.selected = i;
                            cx.notify();
                        }),
                    )
                    .context_menu(move |menu, _, _| host_menu(menu, &me, id.clone(), &i18n))
                    .child(card),
            );
        }
        row.into_any_element()
    }

    fn empty_view(&self, state: &EmptyState, cx: &mut Context<Self>) -> impl IntoElement {
        let i18n = &self.i18n;
        let mut v = div().flex().flex_col().gap_2().p_6().max_w(px(560.));
        let (title, show_choose) = match state {
            EmptyState::NoConfig { .. } => (Some("empty-no-config-title"), true),
            EmptyState::NoHosts { .. } => (Some("empty-no-hosts-title"), true),
            EmptyState::Loading | EmptyState::NoMatches => (None, false),
        };
        if let Some(t) = title {
            v = v.child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(i18n.tr(t, &[])),
            );
        }
        v = v.child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(self.empty_text().unwrap_or_default()),
        );
        if show_choose {
            v = v.child(
                Button::new("choose-config")
                    .label(SharedString::from(i18n.tr("empty-choose-file", &[])))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(OverviewEvent::ChooseConfig))),
            );
        }
        v
    }
}

/// Whether a column shows metric values.
#[must_use]
pub fn is_metric(c: ColumnId) -> bool {
    rooty_inventory::view_state::METRIC_COLUMNS.contains(&c)
}

fn problem_line(index: usize, r: &ProblemRow, i18n: &I18n) -> impl IntoElement {
    let location = if r.line == 0 {
        i18n.tr_text("problem-location-file", &[("file", r.file.clone())])
    } else {
        i18n.tr_text(
            "problem-location",
            &[("file", r.file.clone()), ("line", r.line.to_string())],
        )
    };
    let message = i18n.tr_text(r.message_id, &r.args);
    div()
        .id(("problem", index))
        .role(Role::ListItem)
        .text_sm()
        .flex()
        .gap_2()
        .child(div().font_family("monospace").child(location))
        .child(div().child(message))
}

impl Render for OverviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.model.empty_state() {
            Some(
                state @ (EmptyState::Loading
                | EmptyState::NoConfig { .. }
                | EmptyState::NoHosts { .. }),
            ) => self.empty_view(&state, cx).into_any_element(),
            _ if self.model.is_list() => {
                DataTable::new(&self.table).stripe(true).into_any_element()
            }
            Some(state @ EmptyState::NoMatches) => self.empty_view(&state, cx).into_any_element(),
            None => div()
                .id("host-cards-region")
                .role(Role::List)
                .aria_label(SharedString::from(self.i18n.tr("hosts-table", &[])))
                .flex_1()
                .flex()
                .child(self.cards(window, cx))
                .into_any_element(),
        };
        div()
            .id("overview")
            .track_focus(&self.focus)
            .key_context("Overview")
            .on_key_down(cx.listener(Self::on_key))
            .role(Role::Region)
            .aria_label(SharedString::from(self.i18n.tr("overview-region", &[])))
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child(self.toolbar(cx))
            .children(self.problems_panel(cx))
            .child(div().flex_1().min_h_0().flex().flex_col().child(body))
    }
}

impl gpui::Focusable for OverviewView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
