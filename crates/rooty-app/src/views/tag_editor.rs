//! The tag editor dialog (FR-013, FR-013c): the host's tags as removable chips, a field to
//! add tags (comma-separated; Enter adds), suggestions from tags used on other hosts, and
//! the wildcard-block warning before the first tag is written to such a block. Saving is
//! done by the caller.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _};

use crate::i18n::I18n;
use crate::tag_editor::TagEditor;

/// Most suggestions shown at once.
const MAX_SUGGESTIONS: usize = 12;

/// Saves the edited tags.
pub type OnSave = Rc<dyn Fn(Vec<String>, &mut Window, &mut App)>;

/// The dialog's content.
pub struct TagEditorView {
    model: TagEditor,
    input: Entity<InputState>,
    error: Option<SharedString>,
    i18n: Rc<I18n>,
    _subscription: Subscription,
}

impl TagEditorView {
    /// Content for `model`.
    pub fn new(
        model: TagEditor,
        i18n: Rc<I18n>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = SharedString::from(i18n.tr("tag-editor-placeholder", &[]));
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this: &mut Self, _, e, window, cx| match e {
                InputEvent::PressEnter { .. } => this.add_from_input(window, cx),
                InputEvent::Change => {
                    this.error = None;
                    cx.notify();
                }
                _ => {}
            },
        );
        Self {
            model,
            input,
            error: None,
            i18n,
            _subscription: sub,
        }
    }

    /// The input field (focused when the dialog opens).
    #[must_use]
    pub fn input(&self) -> &Entity<InputState> {
        &self.input
    }

    /// The edited tags.
    #[must_use]
    pub fn tags(&self) -> Vec<String> {
        self.model.tags.clone()
    }

    /// Whether anything changed.
    #[must_use]
    pub fn changed(&self) -> bool {
        self.model.changed()
    }

    fn add(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.model.add(text) {
            Ok(()) => {
                self.error = None;
                self.input.update(cx, |s, cx| s.set_value("", window, cx));
                cx.notify();
                true
            }
            Err(e) => {
                self.error = Some(SharedString::from(self.i18n.tr(e.message_id(), &[])));
                cx.notify();
                false
            }
        }
    }

    fn add_from_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        self.add(&text, window, cx);
    }

    fn chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let mut list = div()
            .id("tag-chips")
            .role(Role::List)
            .aria_label(SharedString::from(self.i18n.tr("tag-editor-current", &[])))
            .flex()
            .flex_wrap()
            .gap_2();
        if self.model.tags.is_empty() {
            list = list.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(self.i18n.tr("tag-editor-none", &[]))),
            );
        }
        for (i, t) in self.model.tags.iter().enumerate() {
            let remove = self
                .i18n
                .tr_text("tag-editor-remove", &[("tag", t.clone())]);
            list = list.child(
                div()
                    .id(("tag-chip", i))
                    .role(Role::ListItem)
                    .flex()
                    .items_center()
                    .gap_1()
                    .pl_2()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .child(SharedString::from(t.clone()))
                    .child(
                        Button::new(("tag-remove", i))
                            .label("×")
                            .ghost()
                            .xsmall()
                            .tooltip(SharedString::from(remove.clone()))
                            .accessibility_label(SharedString::from(remove))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.model.remove(i);
                                cx.notify();
                            })),
                    ),
            );
        }
        list
    }
}

impl Render for TagEditorView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let i18n = Rc::clone(&self.i18n);
        let mut body = div().flex().flex_col().gap_3().min_w_96();
        if let Some(names) = self.model.mixed_block_warning() {
            body = body.child(
                div()
                    .id("tag-mixed-warning")
                    .role(Role::Note)
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().warning)
                    .child(SharedString::from(
                        i18n.tr_text("tag-editor-mixed-block", &[("names", names)]),
                    )),
            );
        }
        body = body.child(self.chips(cx)).child(
            div()
                .flex()
                .gap_2()
                .child(div().flex_1().child(Input::new(&self.input)))
                .child(
                    Button::new("tag-add")
                        .label(SharedString::from(i18n.tr("tag-editor-add", &[])))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.add_from_input(window, cx);
                        })),
                ),
        );
        if let Some(e) = &self.error {
            body = body.child(
                div()
                    .id("tag-error")
                    .role(Role::Alert)
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(e.clone()),
            );
        }
        let prefix = self.input.read(cx).value().to_string();
        let suggestions: Vec<String> = self
            .model
            .suggestions(&prefix)
            .into_iter()
            .take(MAX_SUGGESTIONS)
            .collect();
        if !suggestions.is_empty() {
            let mut row = div()
                .id("tag-suggestions")
                .role(Role::Group)
                .aria_label(SharedString::from(i18n.tr("tag-editor-suggestions", &[])))
                .flex()
                .flex_wrap()
                .gap_1()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .child(SharedString::from(i18n.tr("tag-editor-suggestions", &[]))),
                );
            for (i, s) in suggestions.into_iter().enumerate() {
                row = row.child(
                    Button::new(("tag-suggestion", i))
                        .label(SharedString::from(format!("+ {s}")))
                        .ghost()
                        .xsmall()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.add(&s, window, cx);
                        })),
                );
            }
            body = body.child(row);
        }
        body
    }
}

/// Opens the editor for `model`; Save calls `on_save` with the new tags.
pub fn open(window: &mut Window, cx: &mut App, model: TagEditor, i18n: &Rc<I18n>, on_save: OnSave) {
    let title =
        SharedString::from(i18n.tr_text("tag-editor-title", &[("host", model.host_id.clone())]));
    let save = SharedString::from(i18n.tr("tag-editor-save", &[]));
    let cancel = SharedString::from(i18n.tr("dialog-cancel", &[]));
    let view = cx.new(|cx| TagEditorView::new(model, Rc::clone(i18n), window, cx));
    let input = view.read(cx).input().clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let changed = view.read(cx).changed();
        let (v, on_save) = (view.clone(), Rc::clone(&on_save));
        dialog.title(title.clone()).child(view.clone()).footer(
            div()
                .flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("tag-cancel")
                        .label(cancel.clone())
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(
                    Button::new("tag-save")
                        .primary()
                        .label(save.clone())
                        .disabled(!changed)
                        .on_click(move |_, window, cx| {
                            let tags = v.read(cx).tags();
                            window.close_dialog(cx);
                            on_save(tags, window, cx);
                        }),
                ),
        )
    });
    input.update(cx, |s, cx| s.focus(window, cx));
}
