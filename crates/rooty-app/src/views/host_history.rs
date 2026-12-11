//! The history section of host details (FR-017i) and the line saying what is saved in the
//! system keychain for the host (FR-017f).

use std::rc::Rc;

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gpui_component::ActiveTheme as _;
use gpui_component::button::{Button, ButtonVariants as _};

use crate::host_history::HistoryRow;
use crate::i18n::I18n;

/// Clears the host's history (root view); the details sheet closes afterwards.
pub type OnClear = Rc<dyn Fn(&mut Window, &mut App)>;

/// The history table, newest first, with "Clear this host's history".
pub fn section(
    rows: &[HistoryRow],
    i18n: &I18n,
    on_clear: Option<OnClear>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let title = SharedString::from(i18n.tr("history-title", &[]));
    let mut table = div()
        .id("history")
        .role(Role::Table)
        .aria_label(title.clone())
        .flex()
        .flex_col()
        .gap_1()
        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title));
    if rows.is_empty() {
        return table.child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(i18n.tr("history-empty", &[])),
        );
    }
    let header = |id: &str| {
        div()
            .flex_1()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(i18n.tr(id, &[]))
    };
    table = table.child(
        div()
            .id("history-header")
            .role(Role::Row)
            .flex()
            .gap_2()
            .child(header("history-col-started"))
            .child(header("history-col-duration"))
            .child(header("history-col-ended")),
    );
    for (i, r) in rows.iter().enumerate() {
        table = table.child(
            div()
                .id(("history-row", i))
                .role(Role::Row)
                .flex()
                .gap_2()
                .text_sm()
                .child(div().flex_1().child(r.started.clone()))
                .child(div().flex_1().child(r.duration.clone()))
                .child(div().flex_1().child(r.ended.clone())),
        );
    }
    if let Some(on_clear) = on_clear {
        table = table.child(
            Button::new("history-clear")
                .ghost()
                .label(i18n.tr("history-clear-host", &[]))
                .on_click(move |_, window, cx| on_clear(window, cx)),
        );
    }
    table
}

/// "Saved in the system keychain: password" or "Nothing saved …".
#[must_use]
pub fn saved_secrets_line(saved: &[rooty_ssh::keyring::Account], i18n: &I18n) -> String {
    if saved.is_empty() {
        return i18n.tr("details-no-saved-secrets", &[]);
    }
    let what: Vec<String> = saved
        .iter()
        .map(|a| match a {
            rooty_ssh::keyring::Account::Password { .. } => {
                i18n.tr("save-secret-kind-password", &[])
            }
            rooty_ssh::keyring::Account::Passphrase { key_file, .. } => {
                format!(
                    "{} ({key_file})",
                    i18n.tr("save-secret-kind-passphrase", &[])
                )
            }
        })
        .collect();
    i18n.tr_text("details-saved-secrets", &[("what", what.join(", "))])
}
