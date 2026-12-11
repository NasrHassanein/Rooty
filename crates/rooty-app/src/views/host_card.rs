//! A host as a card (FR-004, FR-016c, FR-019a). The text helpers are shared with the list
//! view and host details; with metrics off a card has no metric area.

use gpui::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, px,
};
use gpui_component::ActiveTheme as _;
use rooty_inventory::Host;
use rooty_sshconfig::HostKeyPolicy;

use crate::i18n::I18n;

/// Card width in logical pixels; the overview fits as many per row as there is room for.
pub const CARD_WIDTH: f32 = 280.0;
/// Card height in logical pixels (equal heights keep the grid virtualizable).
pub const CARD_HEIGHT: f32 = 132.0;

/// `user@host:port`; the user is the OS user when the config sets none.
#[must_use]
pub fn target_text(host: &Host, os_user: &str, i18n: &I18n) -> String {
    let e = &host.effective;
    i18n.tr_text(
        "host-target",
        &[
            ("user", e.user.clone().unwrap_or_else(|| os_user.to_owned())),
            ("host", e.hostname.clone()),
            ("port", e.port.to_string()),
        ],
    )
}

/// "via bastion, jump2" or "via `ProxyCommand`", if the host connects through another.
#[must_use]
pub fn jump_text(host: &Host, i18n: &I18n) -> Option<String> {
    let e = &host.effective;
    if !e.proxy_jump.is_empty() {
        Some(i18n.tr_text("host-via", &[("jump", e.proxy_jump.join(", "))]))
    } else if e.proxy_command {
        Some(i18n.tr("host-via-command", &[]))
    } else {
        None
    }
}

/// The FR-016c marker: text, never color alone.
#[must_use]
pub fn host_key_marker(policy: HostKeyPolicy, i18n: &I18n) -> Option<String> {
    match policy {
        HostKeyPolicy::Strict => None,
        HostKeyPolicy::AcceptNew => Some(i18n.tr("host-key-accept-new", &[])),
        HostKeyPolicy::Off => Some(i18n.tr("host-key-off", &[])),
    }
}

/// Tag names joined for display.
#[must_use]
pub fn tags_text(host: &Host) -> String {
    host.tags
        .iter()
        .map(|t| t.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Everything a screen reader announces for a card, in reading order.
#[must_use]
pub fn card_label(host: &Host, os_user: &str, i18n: &I18n) -> String {
    let mut parts = vec![host.id.clone(), target_text(host, os_user, i18n)];
    parts.extend(jump_text(host, i18n));
    parts.extend(host_key_marker(host.host_key_policy, i18n));
    if !host.tags.is_empty() {
        parts.push(i18n.tr_text("host-tags", &[("tags", tags_text(host))]));
    }
    if host.match_dependent {
        parts.push(i18n.tr("host-match-note", &[]));
    }
    parts.join(", ")
}

/// Draws one card. `selected` gives it the focus ring.
pub fn render(host: &Host, os_user: &str, i18n: &I18n, selected: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let mut card = div()
        .id(ElementId::Name(SharedString::from(format!(
            "host-card-{}",
            host.id
        ))))
        .role(Role::ListItem)
        .aria_label(SharedString::from(card_label(host, os_user, i18n)))
        .aria_selected(selected)
        .w(px(CARD_WIDTH))
        .h(px(CARD_HEIGHT))
        .flex_shrink_0()
        .p_3()
        .flex()
        .flex_col()
        .gap_1()
        .rounded_lg()
        .border_1()
        .border_color(if selected { theme.ring } else { theme.border })
        .bg(theme.secondary)
        .overflow_hidden()
        .cursor_pointer()
        .child(
            div()
                .text_base()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .truncate()
                .child(host.id.clone()),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .truncate()
                .child(target_text(host, os_user, i18n)),
        );
    if let Some(jump) = jump_text(host, i18n) {
        card = card.child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .truncate()
                .child(jump),
        );
    }
    if let Some(marker) = host_key_marker(host.host_key_policy, i18n) {
        card = card.child(
            div()
                .text_xs()
                .px_1()
                .rounded_sm()
                .border_1()
                .border_color(theme.warning)
                .text_color(theme.foreground)
                .truncate()
                .child(marker),
        );
    }
    if !host.tags.is_empty() {
        card = card.child(
            div()
                .flex()
                .gap_1()
                .overflow_hidden()
                .children(host.tags.iter().map(|t| {
                    div()
                        .text_xs()
                        .px_1()
                        .rounded_sm()
                        .bg(theme.muted)
                        .child(t.name.clone())
                })),
        );
    }
    card.into_any_element()
}
