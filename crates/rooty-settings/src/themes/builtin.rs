//! The built-in themes: each has a light and a dark palette; foreground on background meets
//! 4.5:1 and colored ANSI text 3:1 (FR-010b, checked by tests).

use super::{Palette, Rgb, Source, Theme};

fn palette(fg: &str, bg: &str, ansi: [&str; 16]) -> Palette {
    let p = |s: &str| Rgb::parse(s).unwrap_or(Rgb(0, 0, 0));
    Palette::new(p(fg), p(bg), ansi.map(p), None, None)
}

/// The built-in themes; the first is the default (`rooty-classic`).
#[must_use]
pub fn builtins() -> Vec<Theme> {
    let theme = |id: &str, name: &str, light: Palette, dark: Palette| Theme {
        id: id.into(),
        name: name.into(),
        source: Source::BuiltIn,
        light,
        dark,
    };
    vec![
        theme(
            "rooty-classic",
            "Rooty Classic",
            palette(
                "#1f2328",
                "#fbfbfa",
                [
                    "#1f2328", "#b3261e", "#1f7a3a", "#7a5a00", "#0b5cad", "#7a3fa0", "#0b6e6e",
                    "#dfe3e8", "#57606a", "#c93c33", "#24884a", "#8f6a00", "#1567c4", "#8b4cb3",
                    "#0f7f7f", "#ffffff",
                ],
            ),
            palette(
                "#d8dee4",
                "#1b1f24",
                [
                    "#2a3038", "#f0717a", "#7ccf8a", "#e5c07b", "#6cb0f5", "#c792ea", "#5fd4d4",
                    "#c8ced6", "#5c6673", "#ff8f96", "#9ce0a6", "#f2d599", "#94c6ff", "#dbb2f5",
                    "#86e6e6", "#f4f6f8",
                ],
            ),
        ),
        theme(
            "rooty-dusk",
            "Rooty Dusk",
            palette(
                "#221d2e",
                "#f7f4fb",
                [
                    "#221d2e", "#b0283f", "#1e7a45", "#7d5500", "#2f55b8", "#7d3bb0", "#0d6d74",
                    "#e2dcea", "#5d5670", "#c23a52", "#268852", "#8d6200", "#3d63c8", "#8c4bc0",
                    "#137b82", "#ffffff",
                ],
            ),
            palette(
                "#e6e1f0",
                "#1d1a26",
                [
                    "#2c2838", "#ff7a90", "#8bd9a0", "#ffd27a", "#8fb2ff", "#d6a2ff", "#7fdbe0",
                    "#cfc8dd", "#625b75", "#ff98aa", "#a6e8b8", "#ffe09e", "#adc6ff", "#e3bcff",
                    "#a0e8ec", "#f6f2fc",
                ],
            ),
        ),
        theme(
            "rooty-forest",
            "Rooty Forest",
            palette(
                "#1c2a20",
                "#f6f8f3",
                [
                    "#1c2a20", "#a8352a", "#2b7330", "#735d00", "#1f5f95", "#7b4396", "#13695e",
                    "#dde3d8", "#58665c", "#bb4538", "#33823a", "#836b00", "#2a6ea8", "#8a52a6",
                    "#197a6d", "#ffffff",
                ],
            ),
            palette(
                "#dfe8dc",
                "#17201a",
                [
                    "#253029", "#f08a7a", "#8fd48a", "#e3c96e", "#7fb7e0", "#c9a0dc", "#76cfc0",
                    "#c9d4c6", "#56645a", "#ffa395", "#a9e2a4", "#eed98f", "#9dc9ea", "#d8b8e6",
                    "#96ddd0", "#f2f7f0",
                ],
            ),
        ),
        theme(
            "rooty-high-contrast",
            "Rooty High Contrast",
            palette(
                "#000000",
                "#ffffff",
                [
                    "#000000", "#a30000", "#006b12", "#5c4a00", "#0040a8", "#860086", "#005c5c",
                    "#d9d9d9", "#4d4d4d", "#b80000", "#007a14", "#6b5600", "#004dc2", "#990099",
                    "#006b6b", "#ffffff",
                ],
            ),
            palette(
                "#ffffff",
                "#000000",
                [
                    "#000000", "#ff6b6b", "#5dff7a", "#ffe14d", "#6bb6ff", "#ff8cff", "#4dffff",
                    "#e6e6e6", "#8c8c8c", "#ff9999", "#99ffaa", "#fff099", "#99ccff", "#ffb3ff",
                    "#99ffff", "#ffffff",
                ],
            ),
        ),
    ]
}
