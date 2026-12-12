//! Group headers in the overview (FR-011, FR-014): a disclosure row with the group name and
//! host count, announced as a button with its expanded state and nesting level. Clicking it,
//! or Enter/Space when selected, collapses or expands the group; the state is saved with
//! the view settings.

use gpui::{App, Div, FontWeight, ParentElement as _, SharedString, Styled as _, div, px};
use gpui_component::ActiveTheme as _;

use crate::group_header::HeaderRow;
use crate::i18n::I18n;

/// Height of a header row in the card view.
pub const HEADER_HEIGHT: f32 = 36.0;
/// Indent per nesting level, logical pixels.
const INDENT: f32 = 16.0;

/// The disclosure arrow.
#[must_use]
pub fn chevron(h: &HeaderRow) -> &'static str {
    if h.collapsed { "▸" } else { "▾" }
}

fn count_text(h: &HeaderRow, i18n: &I18n) -> String {
    i18n.integer(i64::try_from(h.count).unwrap_or(i64::MAX))
}

/// Text for the list view's first cell.
#[must_use]
pub fn cell_text(h: &HeaderRow, i18n: &I18n) -> String {
    let indent = "  ".repeat(h.depth);
    format!(
        "{indent}{} {}  ({})",
        chevron(h),
        h.title(i18n),
        count_text(h, i18n)
    )
}

/// The header's content for the card view; the overview adds the id, role, click handler
/// and the tag menu.
#[must_use]
pub fn render(h: &HeaderRow, i18n: &I18n, selected: bool, cx: &App) -> Div {
    let theme = cx.theme();
    #[allow(clippy::cast_precision_loss)] // nesting depth is small
    let indent = h.depth as f32 * INDENT;
    let mut row = div()
        .h(px(HEADER_HEIGHT))
        .pl(px(indent + 4.0))
        .pr_2()
        .flex()
        .items_center()
        .gap_2()
        .rounded_md()
        .cursor_pointer()
        .child(div().w(px(12.)).child(chevron(h)))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(SharedString::from(h.title(i18n))),
        )
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(SharedString::from(count_text(h, i18n))),
        );
    if selected {
        row = row.border_2().border_color(theme.ring);
    } else {
        row = row.border_2().border_color(gpui::transparent_black());
    }
    row
}
