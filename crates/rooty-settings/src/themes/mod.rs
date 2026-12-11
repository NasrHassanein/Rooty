//! Terminal color themes (FR-017g; contracts/theme-file.md; research R20): the built-in
//! themes (each with light and dark palettes meeting the FR-010b text contrast) and import
//! from iTerm2, Windows Terminal, Base16 and Alacritty files into Rooty's own theme file.

mod alacritty;
mod base16;
mod builtin;
mod iterm2;
mod windows_terminal;

use std::path::Path;

use toml::{Table, Value};

pub use builtin::builtins;

/// Largest file accepted for import.
pub const MAX_IMPORT_BYTES: usize = 1024 * 1024;
/// `schema_version` of the internal theme file.
pub const SCHEMA_VERSION: i64 = 1;

/// An sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Parses `#rrggbb`, `rrggbb` or `0xrrggbb` (also `#rgb`).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let t = text.trim();
        let h = t
            .strip_prefix("0x")
            .or_else(|| t.strip_prefix("0X"))
            .unwrap_or_else(|| t.trim_start_matches('#'));
        let byte = |s: &str| u8::from_str_radix(s, 16).ok();
        match h.len() {
            6 if h.is_ascii() => Some(Self(byte(&h[0..2])?, byte(&h[2..4])?, byte(&h[4..6])?)),
            3 if h.is_ascii() => {
                let d = |i: usize| byte(&h[i..=i]).map(|v| v * 17);
                Some(Self(d(0)?, d(1)?, d(2)?))
            }
            _ => None,
        }
    }

    /// From 0.0–1.0 components (iTerm2).
    #[must_use]
    pub fn from_unit(r: f64, g: f64, b: f64) -> Option<Self> {
        let c = |v: f64| {
            // Rounded and clamped to 0–255 first, so the cast cannot truncate.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            (v.is_finite() && (0.0..=1.0).contains(&v))
                .then(|| (v * 255.0).round().clamp(0.0, 255.0) as u8)
        };
        Some(Self(c(r)?, c(g)?, c(b)?))
    }

    /// `#rrggbb`.
    #[must_use]
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// WCAG relative luminance.
    #[must_use]
    pub fn luminance(self) -> f64 {
        let f = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.039_28 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(self.0) + 0.7152 * f(self.1) + 0.0722 * f(self.2)
    }

    /// WCAG contrast ratio, 1–21.
    #[must_use]
    pub fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// `self` at `alpha` over `under`.
    #[must_use]
    pub fn over(self, under: Self, alpha: f64) -> Self {
        let mix = |a: u8, b: u8| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let v = (f64::from(a) * alpha + f64::from(b) * (1.0 - alpha))
                .round()
                .clamp(0.0, 255.0) as u8;
            v
        };
        Self(
            mix(self.0, under.0),
            mix(self.1, under.1),
            mix(self.2, under.2),
        )
    }
}

/// Terminal colors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    /// Text.
    pub foreground: Rgb,
    /// Background.
    pub background: Rgb,
    /// Cursor.
    pub cursor: Rgb,
    /// Selection background.
    pub selection: Rgb,
    /// ANSI colors 0–15.
    pub ansi: [Rgb; 16],
}

impl Palette {
    /// A palette with cursor and selection derived when missing (cursor = foreground,
    /// selection = foreground at 30% over background).
    #[must_use]
    pub fn new(
        foreground: Rgb,
        background: Rgb,
        ansi: [Rgb; 16],
        cursor: Option<Rgb>,
        selection: Option<Rgb>,
    ) -> Self {
        Self {
            foreground,
            background,
            cursor: cursor.unwrap_or(foreground),
            selection: selection.unwrap_or_else(|| foreground.over(background, 0.3)),
            ansi,
        }
    }
}

/// Import file formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `.itermcolors`.
    Iterm2,
    /// Windows Terminal `.json`.
    WindowsTerminal,
    /// Base16 `.yaml`.
    Base16,
    /// Alacritty `.toml`.
    Alacritty,
}

impl Format {
    /// The `source` value in the theme file.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Iterm2 => "iterm2",
            Self::WindowsTerminal => "windows-terminal",
            Self::Base16 => "base16",
            Self::Alacritty => "alacritty",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        [
            Self::Iterm2,
            Self::WindowsTerminal,
            Self::Base16,
            Self::Alacritty,
        ]
        .into_iter()
        .find(|f| f.as_str() == s)
    }

    /// From a file extension.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "itermcolors" => Some(Self::Iterm2),
            "json" => Some(Self::WindowsTerminal),
            "yaml" | "yml" => Some(Self::Base16),
            "toml" => Some(Self::Alacritty),
            _ => None,
        }
    }
}

/// Where a theme comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Shipped with Rooty.
    BuiltIn,
    /// Imported from a file.
    Imported(Format),
}

/// A theme (data-model.md `Theme`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    /// `rooty-*` or `imported:<slug>`.
    pub id: String,
    /// Display name, 1–64 characters.
    pub name: String,
    /// Origin.
    pub source: Source,
    /// Light-mode colors.
    pub light: Palette,
    /// Dark-mode colors (same as light for imported themes).
    pub dark: Palette,
}

/// Why a file was not imported (shown to the user).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// Not one of the four formats.
    UnknownExtension,
    /// Larger than [`MAX_IMPORT_BYTES`].
    TooLarge,
    /// The file could not be parsed.
    Parse(String),
    /// A required color is missing.
    Missing(String),
    /// A required color is not a valid color.
    BadColor(String),
}

impl ImportError {
    /// Fluent id and arguments of the message.
    #[must_use]
    pub fn message(&self) -> (&'static str, Option<(&'static str, String)>) {
        match self {
            Self::UnknownExtension => ("theme-error-extension", None),
            Self::TooLarge => ("theme-error-too-large", None),
            Self::Parse(why) => ("theme-error-parse", Some(("reason", why.clone()))),
            Self::Missing(c) => ("theme-error-missing", Some(("color", c.clone()))),
            Self::BadColor(c) => ("theme-error-bad-color", Some(("color", c.clone()))),
        }
    }
}

/// What a parser produces: a name (if the file has one) and the palette.
pub(crate) struct Parsed {
    pub name: Option<String>,
    pub palette: Palette,
}

pub(crate) fn color(value: Option<&str>, key: &str) -> Result<Rgb, ImportError> {
    let v = value.ok_or_else(|| ImportError::Missing(key.to_owned()))?;
    Rgb::parse(v).ok_or_else(|| ImportError::BadColor(key.to_owned()))
}

pub(crate) fn optional(value: Option<&str>) -> Option<Rgb> {
    value.and_then(Rgb::parse)
}

/// Imports a file. Windows Terminal files may hold several schemes: one theme each. The
/// themes get ids `imported:<slug>`, unique against `taken`.
///
/// # Errors
/// [`ImportError`] with the reason.
pub fn import(
    path: &Path,
    bytes: &[u8],
    taken: &dyn Fn(&str) -> bool,
) -> Result<Vec<Theme>, ImportError> {
    let format = Format::from_path(path).ok_or(ImportError::UnknownExtension)?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(ImportError::TooLarge);
    }
    let parsed = match format {
        Format::Iterm2 => vec![iterm2::parse(bytes)?],
        Format::WindowsTerminal => windows_terminal::parse(bytes)?,
        Format::Base16 => vec![base16::parse(bytes)?],
        Format::Alacritty => vec![alacritty::parse(bytes)?],
    };
    let stem = path
        .file_stem()
        .map_or_else(|| "theme".to_owned(), |s| s.to_string_lossy().into_owned());
    let mut ids: Vec<String> = Vec::new();
    Ok(parsed
        .into_iter()
        .map(|p| {
            let name: String = p
                .name
                .filter(|n| !n.trim().is_empty())
                .unwrap_or_else(|| stem.clone())
                .trim()
                .chars()
                .take(64)
                .collect();
            let id = unique_id(&slug(&name), &|id| taken(id) || ids.iter().any(|t| t == id));
            ids.push(id.clone());
            Theme {
                id,
                name,
                source: Source::Imported(format),
                light: p.palette.clone(),
                dark: p.palette,
            }
        })
        .collect())
}

/// Lowercase ASCII words joined by `-` (`theme` if nothing is left).
#[must_use]
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "theme".into()
    } else {
        out.into()
    }
}

fn unique_id(slug: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let base = format!("{IMPORTED_PREFIX}{slug}");
    if !taken(&base) {
        return base;
    }
    (2..=u32::MAX)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or(base)
}

impl Theme {
    /// The palette for the current mode.
    #[must_use]
    pub fn palette(&self, dark: bool) -> &Palette {
        if dark { &self.dark } else { &self.light }
    }

    /// The internal file content (imported themes).
    #[must_use]
    pub fn to_table(&self) -> Table {
        let p = &self.light;
        let mut colors = Table::new();
        colors.insert("foreground".into(), p.foreground.hex().into());
        colors.insert("background".into(), p.background.hex().into());
        colors.insert("cursor".into(), p.cursor.hex().into());
        colors.insert("selection".into(), p.selection.hex().into());
        colors.insert(
            "ansi".into(),
            p.ansi
                .iter()
                .map(|c| Value::from(c.hex()))
                .collect::<Vec<_>>()
                .into(),
        );
        let mut t = Table::new();
        t.insert("schema_version".into(), SCHEMA_VERSION.into());
        t.insert("name".into(), self.name.clone().into());
        if let Source::Imported(f) = self.source {
            t.insert("source".into(), f.as_str().into());
        }
        t.insert("colors".into(), colors.into());
        t
    }

    /// Reads an internal theme file; `slug` is its file stem.
    ///
    /// # Errors
    /// The file is not a valid theme file.
    pub fn from_table(slug: &str, t: &Table) -> Result<Self, ImportError> {
        let s = |v: Option<&Value>| v.and_then(Value::as_str).map(str::to_owned);
        let name = s(t.get("name"))
            .filter(|n| !n.is_empty())
            .ok_or_else(|| ImportError::Missing("name".into()))?;
        let format = s(t.get("source"))
            .as_deref()
            .and_then(Format::parse)
            .ok_or_else(|| ImportError::Missing("source".into()))?;
        let c = t
            .get("colors")
            .and_then(Value::as_table)
            .ok_or_else(|| ImportError::Missing("colors".into()))?;
        let get = |k: &str| c.get(k).and_then(Value::as_str);
        let list: Vec<&str> = c
            .get("ansi")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let ansi = ansi_from(|i| list.get(i).copied(), |i| format!("ansi[{i}]"))?;
        let palette = Palette::new(
            color(get("foreground"), "foreground")?,
            color(get("background"), "background")?,
            ansi,
            optional(get("cursor")),
            optional(get("selection")),
        );
        Ok(Self {
            id: format!("{IMPORTED_PREFIX}{slug}"),
            name,
            source: Source::Imported(format),
            light: palette.clone(),
            dark: palette,
        })
    }
}

/// Builds the 16 ANSI colors from a lookup.
pub(crate) fn ansi_from<'a>(
    get: impl Fn(usize) -> Option<&'a str>,
    key: impl Fn(usize) -> String,
) -> Result<[Rgb; 16], ImportError> {
    let mut out = [Rgb(0, 0, 0); 16];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = color(get(i), &key(i))?;
    }
    Ok(out)
}

/// Prefix of imported theme ids, so they never clash with built-in ones.
pub const IMPORTED_PREFIX: &str = "imported:";

/// Schema version of an imported theme file.
pub const THEME_FILE_VERSION: u32 = 1;

/// The themes available to profiles.
#[derive(Debug, Clone, Default)]
pub struct Library {
    /// Built-in themes, then imported ones sorted by id.
    pub themes: Vec<Theme>,
    /// Imported files that could not be read, with why.
    pub skipped: Vec<(String, ImportError)>,
}

impl Library {
    /// The theme `id`, if present.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Theme> {
        self.themes.iter().find(|t| t.id == id)
    }
}

/// The built-in themes followed by the imported ones in `dir` (`<config>/themes/<slug>.toml`).
#[must_use]
pub fn library(dir: &Path, now: std::time::SystemTime) -> Library {
    let mut lib = Library {
        themes: builtin::builtins(),
        skipped: Vec::new(),
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return lib;
    };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    paths.sort();
    for path in paths {
        let Some(slug) = path.file_stem().and_then(|s| s.to_str()).map(str::to_owned) else {
            continue;
        };
        let mut file = crate::versioned::VersionedFile::new(&path, THEME_FILE_VERSION);
        let (table, _) = file.load(now, |_, _| {});
        match Theme::from_table(&slug, &table) {
            Ok(t) => lib.themes.push(t),
            Err(e) => lib.skipped.push((slug, e)),
        }
    }
    lib
}

/// Stores an imported theme as `dir/<slug>.toml` (the id without its `imported:` prefix,
/// which [`Theme::from_table`] adds back).
///
/// # Errors
/// The file could not be written.
pub fn save_imported(dir: &Path, theme: &Theme) -> Result<(), crate::versioned::SaveError> {
    let slug = theme.id.strip_prefix(IMPORTED_PREFIX).unwrap_or(&theme.id);
    crate::versioned::VersionedFile::new(dir.join(format!("{slug}.toml")), THEME_FILE_VERSION)
        .save(&theme.to_table())
}
