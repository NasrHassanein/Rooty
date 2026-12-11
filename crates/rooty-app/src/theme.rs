//! Light/dark mode, accent colors, high contrast and contrast-checked design tokens
//! (FR-010b, FR-010e).
//!
//! [`ThemeController`] holds the user's choice and the last known OS appearance and
//! recomputes [`Tokens`] synchronously on every change, so new colors are in effect before
//! the next frame is drawn (well within the 1-second requirement).

use rooty_settings::settings::AppearanceMode;

/// An sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Parses `#rrggbb`.
    #[must_use]
    pub fn hex(s: &str) -> Option<Self> {
        let s = s.strip_prefix('#')?;
        if s.len() != 6 || !s.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Self(byte(0)?, byte(2)?, byte(4)?))
    }

    /// WCAG relative luminance, 0.0 (black) to 1.0 (white).
    #[must_use]
    pub fn luminance(self) -> f64 {
        let lin = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(self.0) + 0.7152 * lin(self.1) + 0.0722 * lin(self.2)
    }

    /// Mixes toward `other` by `t` (0.0 = self, 1.0 = other).
    #[must_use]
    pub fn mix(self, other: Self, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        // Rounded values are always within 0..=255.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ch = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as u8;
        Self(
            ch(self.0, other.0),
            ch(self.1, other.1),
            ch(self.2, other.2),
        )
    }
}

/// WCAG contrast ratio between two colors, 1.0 to 21.0.
#[must_use]
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Normal text against its background (FR-010b).
pub const TEXT_CONTRAST: f64 = 4.5;
/// Large text and non-text UI elements (focus rings, borders, indicators).
pub const UI_CONTRAST: f64 = 3.0;

const WHITE: Rgb = Rgb(255, 255, 255);
const BLACK: Rgb = Rgb(0, 0, 0);

/// Moves `color` toward black or white (whichever contrasts with `bg`) until it reaches
/// `ratio` against every background in `bgs`.
#[must_use]
pub fn ensure_contrast(color: Rgb, bgs: &[Rgb], ratio: f64) -> Rgb {
    let dark_bg = bgs.first().is_some_and(|b| b.luminance() < 0.5);
    let target = if dark_bg { WHITE } else { BLACK };
    (0..=20)
        .map(|step| color.mix(target, f64::from(step) / 20.0))
        .find(|c| bgs.iter().all(|bg| contrast(*c, *bg) >= ratio))
        .unwrap_or(target)
}

/// What the OS reports about appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OsAppearance {
    /// Dark mode is on.
    pub dark: bool,
    /// High-contrast mode is on.
    pub high_contrast: bool,
    /// The OS accent color, if it has one.
    pub accent: Option<Rgb>,
}

/// An accent color from Rooty's palette, with a variant per mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accent {
    /// Settings id, for example `blue`.
    pub id: &'static str,
    /// Used in light mode.
    pub light: Rgb,
    /// Used in dark mode.
    pub dark: Rgb,
}

/// The predefined accent palette (FR-010e). Every color meets [`TEXT_CONTRAST`] against the
/// background and surface of its mode (checked by tests).
pub const PALETTE: &[Accent] = &[
    Accent {
        id: "blue",
        light: Rgb(0x0b, 0x5c, 0xd5),
        dark: Rgb(0x6e, 0xa8, 0xff),
    },
    Accent {
        id: "green",
        light: Rgb(0x1d, 0x7a, 0x32),
        dark: Rgb(0x5f, 0xcf, 0x78),
    },
    Accent {
        id: "purple",
        light: Rgb(0x7a, 0x3f, 0xd1),
        dark: Rgb(0xb7, 0x94, 0xff),
    },
    Accent {
        id: "orange",
        light: Rgb(0xb3, 0x47, 0x00),
        dark: Rgb(0xff, 0xa4, 0x5c),
    },
    Accent {
        id: "pink",
        light: Rgb(0xc0, 0x1d, 0x6e),
        dark: Rgb(0xff, 0x7a, 0xb8),
    },
    Accent {
        id: "teal",
        light: Rgb(0x00, 0x75, 0x7a),
        dark: Rgb(0x4f, 0xd1, 0xd9),
    },
    Accent {
        id: "graphite",
        light: Rgb(0x4b, 0x55, 0x63),
        dark: Rgb(0xb8, 0xc0, 0xcc),
    },
];

/// Accent used when the OS has none and the setting is `system`.
pub const DEFAULT_ACCENT: &str = "blue";

/// Colors for host and metric states. Never affected by the accent (FR-010e).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusColors {
    /// OK.
    pub ok: Rgb,
    /// Over threshold or stale.
    pub warning: Rgb,
    /// Unreachable or failed.
    pub error: Rgb,
    /// Host key changed.
    pub key_changed: Rgb,
}

/// Every color the UI uses, for one appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tokens {
    /// Dark appearance.
    pub dark: bool,
    /// High-contrast appearance.
    pub high_contrast: bool,
    /// Window background.
    pub background: Rgb,
    /// Cards, panels, inputs.
    pub surface: Rgb,
    /// Main text.
    pub text: Rgb,
    /// Secondary text.
    pub text_muted: Rgb,
    /// Control borders and separators that identify controls.
    pub border: Rgb,
    /// Keyboard focus ring.
    pub focus_ring: Rgb,
    /// Accent (links, selected items, primary buttons).
    pub accent: Rgb,
    /// Text drawn on an accent fill.
    pub on_accent: Rgb,
    /// State colors.
    pub status: StatusColors,
}

const LIGHT_BG: Rgb = Rgb(0xff, 0xff, 0xff);
const LIGHT_SURFACE: Rgb = Rgb(0xf3, 0xf4, 0xf6);
const DARK_BG: Rgb = Rgb(0x1c, 0x1d, 0x21);
const DARK_SURFACE: Rgb = Rgb(0x26, 0x28, 0x2d);

fn base(dark: bool, accent: Rgb) -> Tokens {
    if dark {
        Tokens {
            dark,
            high_contrast: false,
            background: DARK_BG,
            surface: DARK_SURFACE,
            text: Rgb(0xe6, 0xe8, 0xeb),
            text_muted: Rgb(0xa3, 0xab, 0xb5),
            border: Rgb(0x6e, 0x76, 0x81),
            focus_ring: accent,
            accent,
            on_accent: DARK_BG,
            status: StatusColors {
                ok: Rgb(0x56, 0xd3, 0x64),
                warning: Rgb(0xe3, 0xb3, 0x41),
                error: Rgb(0xff, 0x7b, 0x72),
                key_changed: Rgb(0xd2, 0xa8, 0xff),
            },
        }
    } else {
        Tokens {
            dark,
            high_contrast: false,
            background: LIGHT_BG,
            surface: LIGHT_SURFACE,
            text: Rgb(0x1f, 0x23, 0x28),
            text_muted: Rgb(0x57, 0x60, 0x6a),
            border: Rgb(0x6e, 0x77, 0x81),
            focus_ring: accent,
            accent,
            on_accent: WHITE,
            status: StatusColors {
                ok: Rgb(0x1a, 0x7f, 0x37),
                warning: Rgb(0x87, 0x5a, 0x00),
                error: Rgb(0xcf, 0x22, 0x2e),
                key_changed: Rgb(0x82, 0x50, 0xdf),
            },
        }
    }
}

fn high_contrast(dark: bool) -> Tokens {
    let (bg, fg, hi) = if dark {
        (BLACK, WHITE, Rgb(0xff, 0xff, 0x00))
    } else {
        (WHITE, BLACK, Rgb(0x00, 0x00, 0xc0))
    };
    let status = if dark {
        StatusColors {
            ok: Rgb(0x00, 0xff, 0x00),
            warning: Rgb(0xff, 0xff, 0x00),
            error: Rgb(0xff, 0x80, 0x80),
            key_changed: Rgb(0xff, 0x80, 0xff),
        }
    } else {
        StatusColors {
            ok: Rgb(0x00, 0x60, 0x00),
            warning: Rgb(0x70, 0x40, 0x00),
            error: Rgb(0xb0, 0x00, 0x00),
            key_changed: Rgb(0x60, 0x00, 0xa0),
        }
    };
    Tokens {
        dark,
        high_contrast: true,
        background: bg,
        surface: bg,
        text: fg,
        text_muted: fg,
        border: fg,
        focus_ring: hi,
        accent: hi,
        on_accent: bg,
        status,
    }
}

/// Computes the tokens for a mode setting, an accent setting (`system` or a palette id) and
/// the OS appearance. High contrast wins over both settings.
#[must_use]
pub fn resolve(mode: AppearanceMode, accent: &str, os: OsAppearance) -> Tokens {
    let dark = match mode {
        AppearanceMode::System => os.dark,
        AppearanceMode::Light => false,
        AppearanceMode::Dark => true,
    };
    if os.high_contrast {
        return high_contrast(os.dark);
    }
    let bgs = if dark {
        [DARK_BG, DARK_SURFACE]
    } else {
        [LIGHT_BG, LIGHT_SURFACE]
    };
    let from_palette = |id: &str| {
        PALETTE
            .iter()
            .find(|a| a.id == id)
            .map(|a| if dark { a.dark } else { a.light })
    };
    let accent = match accent {
        "system" => os.accent.map_or_else(
            || from_palette(DEFAULT_ACCENT).unwrap_or(Rgb(0x0b, 0x5c, 0xd5)),
            |c| ensure_contrast(c, &bgs, TEXT_CONTRAST),
        ),
        id => from_palette(id)
            .or_else(|| from_palette(DEFAULT_ACCENT))
            .unwrap_or(Rgb(0x0b, 0x5c, 0xd5)),
    };
    base(dark, accent)
}

/// The user's choice plus the latest OS appearance, and the tokens in effect.
#[derive(Debug, Clone)]
pub struct ThemeController {
    mode: AppearanceMode,
    accent: String,
    os: OsAppearance,
    tokens: Tokens,
}

impl ThemeController {
    /// Starts with the settings and the OS appearance read at start-up.
    #[must_use]
    pub fn new(mode: AppearanceMode, accent: &str, os: OsAppearance) -> Self {
        Self {
            tokens: resolve(mode, accent, os),
            mode,
            accent: accent.to_owned(),
            os,
        }
    }

    /// The tokens to draw with.
    #[must_use]
    pub fn tokens(&self) -> &Tokens {
        &self.tokens
    }

    /// The OS reported a change. Returns whether the tokens changed (then redraw).
    pub fn os_changed(&mut self, os: OsAppearance) -> bool {
        self.os = os;
        self.recompute()
    }

    /// The user changed the settings. Returns whether the tokens changed.
    pub fn settings_changed(&mut self, mode: AppearanceMode, accent: &str) -> bool {
        self.mode = mode;
        accent.clone_into(&mut self.accent);
        self.recompute()
    }

    fn recompute(&mut self) -> bool {
        let next = resolve(self.mode, &self.accent, self.os);
        let changed = next != self.tokens;
        self.tokens = next;
        changed
    }
}
