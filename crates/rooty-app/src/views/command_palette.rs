//! The command palette overlay (contracts/keyboard-shortcuts.md `command_palette::Toggle`).
//! Filtering and selection live in [`crate::command_palette::Palette`]; this view draws them,
//! reads the query from a text field and reports the chosen action.

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Role,
    SharedString, Styled as _, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    ActiveTheme as _,
    input::{Input, InputEvent, InputState},
};

use crate::command_palette::{Entry, Palette};
use crate::i18n::I18n;

/// What the palette reports to its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteEvent {
    /// Run this action, then close.
    Run(&'static str),
    /// Closed without running anything.
    Dismissed,
}

/// Palette view state.
pub struct PaletteView {
    model: Palette,
    input: Entity<InputState>,
    no_results: SharedString,
    unavailable: SharedString,
    dialog_label: SharedString,
    _subscription: Subscription,
}

impl EventEmitter<PaletteEvent> for PaletteView {}

impl Focusable for PaletteView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl PaletteView {
    /// Opens over `entries` and focuses the text field.
    pub fn new(
        entries: Vec<Entry>,
        i18n: &I18n,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = SharedString::from(i18n.tr("palette-placeholder", &[]));
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, input, event, _window, cx| match event {
                InputEvent::Change => {
                    let query = input.read(cx).value();
                    this.model.set_query(&query);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.confirm(cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        input.update(cx, |state, cx| state.focus(window, cx));
        Self {
            model: Palette::new(entries),
            input,
            no_results: i18n.tr("palette-no-results", &[]).into(),
            unavailable: i18n.tr("palette-unavailable", &[]).into(),
            dialog_label: i18n.tr("palette-dialog", &[]).into(),
            _subscription: subscription,
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        if let Some(action) = self.model.confirm() {
            cx.emit(PaletteEvent::Run(action));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "up" => self.model.move_selection(-1),
            "down" => self.model.move_selection(1),
            "escape" => cx.emit(PaletteEvent::Dismissed),
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl Render for PaletteView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let selected = self.model.selected();
        let mut list = div()
            .id("palette-results")
            .role(Role::ListBox)
            .flex()
            .flex_col()
            .max_h(px(360.))
            .overflow_y_scroll();
        let results = self.model.results();
        if results.is_empty() {
            list = list.child(
                div()
                    .p_2()
                    .text_color(theme.muted_foreground)
                    .child(self.no_results.clone()),
            );
        }
        for (i, entry) in results.into_iter().enumerate() {
            let is_selected = i == selected;
            let mut label = entry.title.clone();
            if !entry.available {
                label = format!("{label}, {}", self.unavailable);
            }
            let mut row = div()
                .id(("palette-item", i))
                .role(Role::ListBoxOption)
                .aria_label(SharedString::from(label))
                .aria_selected(is_selected)
                .flex()
                .flex_row()
                .justify_between()
                .px_2()
                .py_1()
                .child(SharedString::from(entry.title.clone()));
            if let Some(keys) = &entry.shortcut {
                row = row
                    .aria_keyshortcuts(SharedString::from(keys.clone()))
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(SharedString::from(keys.clone())),
                    );
            }
            if is_selected {
                row = row.bg(theme.primary).text_color(theme.primary_foreground);
            } else if !entry.available {
                row = row.text_color(theme.muted_foreground);
            }
            list = list.child(row);
        }
        div()
            .id("command-palette")
            .role(Role::Dialog)
            .aria_label(self.dialog_label.clone())
            .on_key_down(cx.listener(Self::on_key))
            .w(px(520.))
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
            .child(list)
    }
}
