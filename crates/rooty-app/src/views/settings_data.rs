//! The Privacy and data page: crash reporting (FR-031) and "Reset Rooty…" (FR-036).

use std::rc::Rc;

use gpui::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, div,
};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;

use crate::views::settings::{SettingsEvent, SettingsView, field, heading};

impl SettingsView {
    pub(in crate::views) fn data_page(
        &mut self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let i18n = Rc::clone(&self.i18n);
        let muted = cx.theme().muted_foreground;
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading(i18n.tr("data-crash-heading", &[])))
            .child(
                Checkbox::new("settings-crash-reports")
                    .label(SharedString::from(i18n.tr("welcome-crash-reports", &[])))
                    .checked(self.crash_reports)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.crash_reports = *checked;
                        cx.emit(SettingsEvent::CrashReports(*checked));
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(muted)
                    .child(i18n.tr("welcome-crash-reports-detail", &[])),
            )
            .child(heading(i18n.tr("data-reset-heading", &[])))
            .child(
                div()
                    .id("data-reset-text")
                    .role(Role::Note)
                    .text_sm()
                    .child(i18n.tr("data-reset-intro", &[])),
            )
            .child(field(
                String::new(),
                Button::new("data-reset")
                    .danger()
                    .label(SharedString::from(i18n.tr("data-reset-button", &[])))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::AskReset))),
            ))
    }
}
