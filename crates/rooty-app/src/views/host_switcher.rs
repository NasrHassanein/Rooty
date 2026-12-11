//! The quick host switcher overlay (FR-010a; contracts/keyboard-shortcuts.md
//! `host_switcher::Toggle`): type part of a name, Enter picks the host.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Role,
    ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    UniformListScrollHandle, Window, div, px, uniform_list,
};
use gpui_component::{
    ActiveTheme as _,
    input::{Input, InputEvent, InputState},
};
use rooty_inventory::Host;

use crate::host_switcher::Switcher;
use crate::i18n::I18n;
use crate::views::host_card::target_text;

/// What the switcher reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwitcherEvent {
    /// Connect to this host.
    Connect(String),
    /// Closed without choosing.
    Dismissed,
}

/// Switcher overlay.
pub struct HostSwitcherView {
    model: Switcher,
    targets: HashMap<String, String>,
    input: Entity<InputState>,
    scroll: UniformListScrollHandle,
    i18n: Rc<I18n>,
    _subscription: Subscription,
}

impl EventEmitter<SwitcherEvent> for HostSwitcherView {}

impl Focusable for HostSwitcherView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl HostSwitcherView {
    /// Opens over `hosts` and focuses the text field.
    pub fn new(
        hosts: &[Host],
        recency: HashMap<String, u64>,
        os_user: &str,
        i18n: Rc<I18n>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = SharedString::from(i18n.tr("switcher-placeholder", &[]));
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, input, event, _, cx| match event {
                InputEvent::Change => {
                    let query = input.read(cx).value();
                    this.model.set_query(&query);
                    this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.confirm(cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        input.update(cx, |s, cx| s.focus(window, cx));
        let targets = hosts
            .iter()
            .map(|h| (h.id.clone(), target_text(h, os_user, &i18n)))
            .collect();
        Self {
            model: Switcher::new(hosts, recency),
            targets,
            input,
            scroll: UniformListScrollHandle::new(),
            i18n,
            _subscription: subscription,
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.model.confirm() {
            cx.emit(SwitcherEvent::Connect(id.to_owned()));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "up" => self.model.move_selection(-1),
            "down" => self.model.move_selection(1),
            "escape" => cx.emit(SwitcherEvent::Dismissed),
            _ => return,
        }
        self.scroll
            .scroll_to_item(self.model.selected(), ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for HostSwitcherView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let count = self.model.results().len();
        let list = if count == 0 {
            div()
                .p_2()
                .text_color(theme.muted_foreground)
                .child(self.i18n.tr("switcher-no-results", &[]))
                .into_any_element()
        } else {
            uniform_list(
                "switcher-results",
                count,
                cx.processor(|this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                    let theme = cx.theme().clone();
                    let results = this.model.results();
                    let selected = this.model.selected();
                    range
                        .map(|i| {
                            let id = results[i];
                            let target = this.targets.get(id).cloned().unwrap_or_default();
                            let mut row = div()
                                .id(("switcher-item", i))
                                .role(Role::ListBoxOption)
                                .aria_label(SharedString::from(format!("{id}, {target}")))
                                .aria_selected(i == selected)
                                .aria_position_in_set(i + 1)
                                .aria_size_of_set(results.len())
                                .flex()
                                .justify_between()
                                .gap_3()
                                .px_2()
                                .py_1()
                                .child(div().truncate().child(id.to_owned()))
                                .child(
                                    div()
                                        .truncate()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child(target),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.model.select(i);
                                    this.confirm(cx);
                                }));
                            if i == selected {
                                row = row.bg(theme.primary).text_color(theme.primary_foreground);
                            }
                            row
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.scroll)
            .h(px(360.))
            .into_any_element()
        };
        div()
            .id("host-switcher")
            .role(Role::Dialog)
            .aria_label(SharedString::from(self.i18n.tr("switcher-dialog", &[])))
            .on_key_down(cx.listener(Self::on_key))
            .w(px(560.))
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .child(Input::new(&self.input))
            .child(div().id("switcher-list").role(Role::ListBox).child(list))
    }
}
