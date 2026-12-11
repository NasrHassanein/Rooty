//! The host overview (FR-006, FR-008, FR-008a, FR-009, FR-037): toolbar with search, view
//! and sort controls, the problems panel, empty states, and the card grid or list table.
//! State lives in [`OverviewModel`]; saved view settings go to the owner through
//! [`OverviewEvent::Save`].

use std::collections::HashMap;

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle, Window,
    div, px, uniform_list,
};
use gpui_component::{
    ActiveTheme as _, Selectable as _,
    button::{Button, ButtonVariants as _},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    table::{ColumnSort, DataTable, TableEvent, TableState},
};
use rooty_inventory::view_state::ViewState;
use rooty_settings::settings::{ColumnId, SortKey, ViewMode, ViewSettings};

use crate::config_watch::Loaded;
use crate::i18n::I18n;
use crate::overview::{EmptyState, OverviewModel, ProblemRow, display_path, move_visible_column};
use crate::views::host_card::{self, CARD_HEIGHT, CARD_WIDTH};
use crate::views::host_list::{HostTable, column_title_id};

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
    cards_scroll: UniformListScrollHandle,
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
            cards_scroll: UniformListScrollHandle::new(),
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
            TableEvent::SelectRow(row) => self.selected = *row,
            TableEvent::DoubleClickedRow(row) => self.open(*row, false, cx),
            _ => {}
        }
    }

    /// Enter or double-click: connect; with Alt: details.
    fn open(&mut self, index: usize, details: bool, cx: &mut Context<Self>) {
        if let Some(host) = self.model.visible().get(index) {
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
        let hosts = self.model.visible();
        let os_user = self.os_user.clone();
        self.table.update(cx, |t, cx| {
            t.delegate_mut().set(
                &hosts,
                columns,
                layout.widths.clone(),
                sort,
                &os_user,
                empty,
            );
            t.refresh(cx);
        });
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
        if self.model.is_list() {
            return; // the table handles its own keys
        }
        let count = self.model.visible().len();
        if count == 0 {
            return;
        }
        let per_row = self.cards_per_row.max(1);
        let next = match event.keystroke.key.as_str() {
            "right" => (self.selected + 1).min(count - 1),
            "left" => self.selected.saturating_sub(1),
            "down" => (self.selected + per_row).min(count - 1),
            "up" => self.selected.saturating_sub(per_row),
            "home" => 0,
            "end" => count - 1,
            "enter" => {
                self.open(self.selected, event.keystroke.modifiers.alt, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.selected = next;
        self.cards_scroll
            .scroll_to_item(next / per_row, ScrollStrategy::Center);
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
        let count = self.model.visible().len();
        let rows = count.div_ceil(per_row);
        uniform_list(
            "host-cards",
            rows,
            cx.processor(
                move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                    let hosts = this.model.visible();
                    range
                        .map(|row| {
                            let start = row * per_row;
                            let end = (start + per_row).min(hosts.len());
                            div()
                                .id(row)
                                .h(px(CARD_HEIGHT + GAP))
                                .flex()
                                .gap(px(GAP))
                                .children((start..end).map(|i| {
                                    let card = host_card::render(
                                        hosts[i],
                                        &this.os_user,
                                        &this.i18n,
                                        i == this.selected,
                                        cx,
                                    );
                                    div()
                                        .id(("card", i))
                                        .on_click(cx.listener(
                                            move |this, e: &gpui::ClickEvent, _, cx| {
                                                this.selected = i;
                                                if e.click_count() >= 2 {
                                                    this.open(i, false, cx);
                                                }
                                                cx.notify();
                                            },
                                        ))
                                        .child(card)
                                }))
                        })
                        .collect()
                },
            ),
        )
        .track_scroll(&self.cards_scroll)
        .flex_1()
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
