//! The notice area at the top of the window (FR-034). Errors stay until their cause is
//! fixed; warnings and information can be dismissed. New or changed notices are announced
//! through a live region (assertive for errors, polite otherwise).

use fluent_bundle::FluentValue;
use gpui::{
    AnyElement, Context, FocusHandle, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Role, SharedString, Styled as _, Window, div, prelude::*,
};
use gpui_component::{ActiveTheme as _, button::Button, live_region::LiveRegion};

use crate::i18n::I18n;
use crate::notices::{Notice, NoticeKind, NoticeRegistry, Severity};

/// The translated text of a notice. Arguments that are whole numbers are passed as numbers
/// so plural forms are chosen correctly.
#[must_use]
pub fn notice_text(i18n: &I18n, notice: &Notice) -> String {
    let args: Vec<(&str, FluentValue<'_>)> = notice
        .content
        .args
        .iter()
        .map(|(k, v)| {
            let value = v
                .parse::<i64>()
                .map_or_else(|_| FluentValue::from(v.as_str()), FluentValue::from);
            (*k, value)
        })
        .collect();
    i18n.tr(notice.content.message, &args)
}

fn severity_id(s: Severity) -> &'static str {
    match s {
        Severity::Error => "notice-severity-error",
        Severity::Warning => "notice-severity-warning",
        Severity::Info => "notice-severity-info",
    }
}

/// Draws the visible notices. `on_dismiss` is called with the notice kind.
pub fn render<V: 'static>(
    notices: &NoticeRegistry,
    i18n: &I18n,
    focus: &FocusHandle,
    on_dismiss: impl Fn(&mut V, NoticeKind, &mut Window, &mut Context<V>) + Clone + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) -> Option<AnyElement> {
    let visible = notices.visible();
    if visible.is_empty() {
        return None;
    }
    let _ = window;
    let theme = cx.theme().clone();
    let mut area = div()
        .id("notice-area")
        .track_focus(focus)
        .role(Role::Region)
        .aria_label(SharedString::from(i18n.tr("notice-area-region", &[])))
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .border_b_1()
        .border_color(theme.border);
    for notice in visible {
        let severity = notice.kind.severity();
        let text = notice_text(i18n, notice);
        let label = i18n.tr(severity_id(severity), &[]);
        let color = match severity {
            Severity::Error => theme.danger,
            Severity::Warning => theme.warning,
            Severity::Info => theme.foreground,
        };
        let id = format!("notice-{:?}", notice.kind);
        let live = LiveRegion::new(
            SharedString::from(format!("{id}-live")),
            SharedString::from(format!("{label}: {text}")),
        );
        let live = if severity == Severity::Error {
            live.assertive()
        } else {
            live
        };
        let mut row = div()
            .id(SharedString::from(id.clone()))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(div().text_color(color).child(SharedString::from(label)))
            .child(div().flex_1().child(SharedString::from(text)))
            .child(live);
        if notice.kind.dismissible() {
            let kind = notice.kind;
            let on_dismiss = on_dismiss.clone();
            row = row.child(
                Button::new(SharedString::from(format!("{id}-dismiss")))
                    .label(SharedString::from(i18n.tr("notice-dismiss", &[])))
                    .on_click(
                        cx.listener(move |this, _, window, cx| on_dismiss(this, kind, window, cx)),
                    ),
            );
        }
        area = area.child(row);
    }
    Some(area.into_any_element())
}
