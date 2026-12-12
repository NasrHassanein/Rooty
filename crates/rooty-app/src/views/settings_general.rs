//! The General page: appearance, closing, tabs at start, updates, logging and the link
//! handler, as rows of choices from [`crate::settings_general`].

use std::rc::Rc;

use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};
use gpui_component::Disableable as _;
use gpui_component::button::Button;
use gpui_component::{ActiveTheme as _, Selectable as _};

use crate::settings_general::{apply, rows};
use crate::views::settings::{SettingsEvent, SettingsView, field};

impl SettingsView {
    pub(in crate::views) fn general_page(
        &mut self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let i18n = Rc::clone(&self.i18n);
        let muted = cx.theme().muted_foreground;
        let mut page = div().flex().flex_col().gap_3();
        for row in rows(&self.general, &self.general_env) {
            let mut buttons = div()
                .id(SharedString::from(format!("general-{}", row.id)))
                .role(Role::RadioGroup)
                .flex()
                .gap_1();
            for c in row.choices {
                let id = row.id;
                let value = c.value;
                buttons = buttons.child(
                    Button::new(SharedString::from(format!("general-{id}-{value}")))
                        .selected(c.selected)
                        .disabled(!c.enabled)
                        .label(SharedString::from(i18n.tr(c.label, &[])))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Ok(next) = apply(&this.general, &this.general_env, id, value) {
                                this.general = next;
                                cx.emit(SettingsEvent::General(next));
                                cx.notify();
                            }
                        })),
                );
            }
            let mut line = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(field(i18n.tr(row.label, &[]), buttons));
            if let Some(note) = row.note {
                line = line.child(
                    div()
                        .pl(gpui::px(212.))
                        .text_sm()
                        .text_color(muted)
                        .child(i18n.tr(note, &[])),
                );
            }
            page = page.child(line);
        }
        page
    }
}
