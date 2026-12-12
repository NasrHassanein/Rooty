//! The status area (FR-010b): the metrics summary as text, focusable so a screen reader reads
//! it. `metrics::AnnounceSummary` focuses it after refreshing the text; background refreshes
//! never move focus or announce anything.

use gpui::{
    AnyElement, App, FocusHandle, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use gpui_component::ActiveTheme as _;

/// The status area: one line of summary text. Empty text draws nothing.
pub fn render(
    text: &SharedString,
    focus: &FocusHandle,
    title: &SharedString,
    cx: &App,
) -> AnyElement {
    if text.is_empty() {
        return div().into_any_element();
    }
    let theme = cx.theme();
    div()
        .id("status-area")
        .role(Role::Status)
        .aria_label(SharedString::from(format!("{title}: {text}")))
        .track_focus(focus)
        .tab_stop(true)
        .px_3()
        .py_1()
        .text_sm()
        .border_t_1()
        .border_color(theme.border)
        .text_color(theme.muted_foreground)
        .focus_visible(|s| s.border_1().border_color(theme.ring))
        .child(text.clone())
        .into_any_element()
}
