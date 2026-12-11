//! The GPUI terminal element (FR-017a, FR-017g): paints a [`Frame`] cell by cell with the
//! profile's font, size and cursor style. Every run is placed at its column, so wide and
//! fallback glyphs never shift the rest of the row.

use gpui::{
    App, BorderStyle, Bounds, Font, FontStyle, FontWeight, Hsla, IntoElement, Pixels, Point,
    SharedString, StrikethroughStyle, Styled as _, TextAlign, TextRun, UnderlineStyle, Window,
    canvas, fill, outline, point, px, size,
};
use rooty_settings::settings::CursorStyle;
use rooty_settings::themes::Rgb;

use crate::core::pty::Size;
use crate::view::frame::{Frame, Run};

/// Line height as a multiple of the font size.
pub const LINE_HEIGHT: f32 = 1.25;
/// Width of the bar and height of the underline cursor.
pub const CURSOR_THICKNESS: f32 = 2.0;

/// Font and cell size of a tab.
#[derive(Debug, Clone)]
pub struct Metrics {
    /// Regular font.
    pub font: Font,
    /// Font size.
    pub font_size: Pixels,
    /// One cell.
    pub cell: gpui::Size<Pixels>,
}

impl Metrics {
    /// Measures `family` at `font_size` points.
    #[must_use]
    pub fn measure(family: SharedString, font_size: f32, window: &Window) -> Self {
        let font = gpui::font(family);
        let font_size = px(font_size);
        let text = window.text_system();
        let id = text.resolve_font(&font);
        let width = text
            .advance(id, font_size, 'm')
            .map_or(font_size * 0.6, |s| s.width);
        Self {
            font,
            font_size,
            cell: size(width, (font_size * LINE_HEIGHT).round()),
        }
    }

    /// How many columns and rows fit in `bounds` (at least 2×1).
    #[must_use]
    pub fn grid(&self, bounds: gpui::Size<Pixels>) -> Size {
        let fit = |total: Pixels, one: Pixels| {
            let n = (total / one).floor();
            // Clamped to u16 first, so the cast cannot truncate.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = n.clamp(1.0, f32::from(u16::MAX)) as u16;
            n
        };
        Size {
            cols: fit(bounds.width, self.cell.width).max(2),
            rows: fit(bounds.height, self.cell.height),
        }
    }
}

/// GPUI color of a theme color.
#[must_use]
pub fn hsla(c: Rgb) -> Hsla {
    gpui::rgb(u32::from(c.0) << 16 | u32::from(c.1) << 8 | u32::from(c.2)).into()
}

/// How the cursor looks right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorView {
    /// Shown in the current blink phase.
    pub visible: bool,
    /// The terminal has keyboard focus (an unfocused block cursor is drawn hollow).
    pub focused: bool,
}

/// Called during layout with the terminal's bounds, so the owner can resize the grid and
/// map mouse positions to cells.
pub type OnSize = Box<dyn Fn(Bounds<Pixels>, &mut Window, &mut App)>;

/// The element for one frame.
pub fn terminal(
    frame: Frame,
    metrics: Metrics,
    cursor: CursorView,
    on_size: OnSize,
) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| on_size(bounds, window, cx),
        move |bounds, (), window, cx| paint(&frame, &metrics, cursor, bounds, window, cx),
    )
    .size_full()
}

/// The visible cell under a position inside the terminal's bounds.
#[must_use]
pub fn cell_at(
    metrics: &Metrics,
    origin: Point<Pixels>,
    position: Point<Pixels>,
) -> (usize, usize) {
    let rel = position - origin;
    let index = |v: Pixels, one: Pixels| {
        // Clamped to 0 and below the grid size first, so the cast cannot truncate.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = (v / one).floor().clamp(0.0, f32::from(u16::MAX)) as usize;
        n
    };
    (
        index(rel.y, metrics.cell.height),
        index(rel.x, metrics.cell.width),
    )
}

fn cell_origin(bounds: Bounds<Pixels>, m: &Metrics, row: usize, col: usize) -> Point<Pixels> {
    // Row and column counts are bounded by the grid size (u16), so the casts are exact.
    #[allow(clippy::cast_precision_loss)]
    point(
        bounds.origin.x + m.cell.width * col as f32,
        bounds.origin.y + m.cell.height * row as f32,
    )
}

fn run_font(base: &Font, run: &Run) -> Font {
    let mut font = base.clone();
    if run.style.bold {
        font.weight = FontWeight::BOLD;
    }
    if run.style.italic {
        font.style = FontStyle::Italic;
    }
    font
}

fn text_run(m: &Metrics, run: &Run, color: Hsla) -> TextRun {
    TextRun {
        len: run.text.len(),
        font: run_font(&m.font, run),
        color,
        background_color: None,
        underline: run.style.underline.then_some(UnderlineStyle {
            thickness: px(1.0),
            color: Some(color),
            wavy: false,
        }),
        strikethrough: run.style.strike.then_some(StrikethroughStyle {
            thickness: px(1.0),
            color: Some(color),
        }),
    }
}

fn paint_text(
    text: &str,
    run: TextRun,
    origin: Point<Pixels>,
    m: &Metrics,
    window: &mut Window,
    cx: &mut App,
) {
    let line = window.text_system().shape_line(
        SharedString::from(text.to_owned()),
        m.font_size,
        &[run],
        None,
    );
    let _ = line.paint(origin, m.cell.height, TextAlign::Left, None, window, cx);
}

/// Paints `frame` into `bounds`.
pub fn paint(
    frame: &Frame,
    m: &Metrics,
    cursor: CursorView,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    window.paint_quad(fill(bounds, hsla(frame.background)));
    for (row, runs) in frame.rows.iter().enumerate() {
        for run in runs {
            let origin = cell_origin(bounds, m, row, run.col);
            #[allow(clippy::cast_precision_loss)]
            let width = m.cell.width * run.cols as f32;
            if let Some(bg) = run.style.bg {
                window.paint_quad(fill(
                    Bounds::new(origin, size(width, m.cell.height)),
                    hsla(bg),
                ));
            }
            if run.text.trim().is_empty() && !run.style.underline && !run.style.strike {
                continue;
            }
            paint_text(
                &run.text,
                text_run(m, run, hsla(run.style.fg)),
                origin,
                m,
                window,
                cx,
            );
        }
    }
    let Some(c) = frame.cursor.filter(|_| cursor.visible) else {
        return;
    };
    let origin = cell_origin(bounds, m, c.row, c.col);
    let color = hsla(c.color);
    let cell = Bounds::new(origin, m.cell);
    match c.style {
        CursorStyle::Block if cursor.focused => {
            window.paint_quad(fill(cell, color));
            // The character under the cursor in the background color.
            if let Some((run, offset)) = run_at(frame, c.row, c.col)
                && let Some(ch) = run.text.chars().nth(offset)
            {
                let ch = ch.to_string();
                let mut r = text_run(m, run, hsla(frame.background));
                r.len = ch.len();
                paint_text(&ch, r, origin, m, window, cx);
            }
        }
        CursorStyle::Block => window.paint_quad(outline(cell, color, BorderStyle::Solid)),
        CursorStyle::Bar => window.paint_quad(fill(
            Bounds::new(origin, size(px(CURSOR_THICKNESS), m.cell.height)),
            color,
        )),
        CursorStyle::Underline => {
            let y = origin.y + m.cell.height - px(CURSOR_THICKNESS);
            window.paint_quad(fill(
                Bounds::new(point(origin.x, y), size(m.cell.width, px(CURSOR_THICKNESS))),
                color,
            ));
        }
    }
}

/// The run covering a cell, and the character offset in it.
#[must_use]
pub fn run_at(frame: &Frame, row: usize, col: usize) -> Option<(&Run, usize)> {
    frame
        .rows
        .get(row)?
        .iter()
        .find(|r| (r.col..r.col + r.cols).contains(&col))
        .map(|r| {
            let offset = if r.text.chars().count() == r.cols {
                col - r.col
            } else {
                0
            };
            (r, offset)
        })
}
