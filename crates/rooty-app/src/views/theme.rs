//! Applies [`Tokens`] to the component library's theme.

use gpui::{App, Hsla, Rgba};
use gpui_component::{Theme, ThemeMode};

use crate::theme::{Rgb, Tokens};

/// Converts a token color to GPUI's color type.
#[must_use]
pub fn hsla(c: Rgb) -> Hsla {
    Rgba {
        r: f32::from(c.0) / 255.0,
        g: f32::from(c.1) / 255.0,
        b: f32::from(c.2) / 255.0,
        a: 1.0,
    }
    .into()
}

/// Makes `tokens` the colors of every window; windows redraw on their next frame.
pub fn apply(tokens: &Tokens, cx: &mut App) {
    let mode = if tokens.dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    Theme::change(mode, None, cx);
    let t = *tokens;
    Theme::update(cx, |theme| {
        let c = &mut theme.colors;
        c.background = hsla(t.background);
        c.popover = hsla(t.surface);
        c.secondary = hsla(t.surface);
        c.list = hsla(t.background);
        c.foreground = hsla(t.text);
        c.popover_foreground = hsla(t.text);
        c.secondary_foreground = hsla(t.text);
        c.muted_foreground = hsla(t.text_muted);
        c.border = hsla(t.border);
        c.input = hsla(t.border);
        c.ring = hsla(t.focus_ring);
        c.primary = hsla(t.accent);
        c.primary_foreground = hsla(t.on_accent);
        c.accent_foreground = hsla(t.text);
        c.link = hsla(t.accent);
        c.list_active_border = hsla(t.accent);
        c.success = hsla(t.status.ok);
        c.warning = hsla(t.status.warning);
        c.danger = hsla(t.status.error);
    });
}
