//! Alacritty TOML: only `[colors.primary]`, `[colors.normal]`, `[colors.bright]`, and the
//! optional cursor and selection colors.

use toml::{Table, Value};

use super::{ImportError, Palette, Parsed, ansi_from, color, optional};

const NAMES: [&str; 8] = [
    "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
];

pub(super) fn parse(bytes: &[u8]) -> Result<Parsed, ImportError> {
    let text = std::str::from_utf8(bytes).map_err(|e| ImportError::Parse(e.to_string()))?;
    let t: Table = text
        .parse()
        .map_err(|e: toml::de::Error| ImportError::Parse(e.message().to_owned()))?;
    let colors = t
        .get("colors")
        .and_then(Value::as_table)
        .ok_or_else(|| ImportError::Missing("colors".into()))?;
    let section = |s: &str| colors.get(s).and_then(Value::as_table);
    let get = |s: &str, k: &str| section(s).and_then(|t| t.get(k)).and_then(Value::as_str);
    let ansi = ansi_from(
        |i| {
            if i < 8 {
                get("normal", NAMES[i])
            } else {
                get("bright", NAMES[i - 8])
            }
        },
        |i| {
            if i < 8 {
                format!("normal.{}", NAMES[i])
            } else {
                format!("bright.{}", NAMES[i - 8])
            }
        },
    )?;
    let palette = Palette::new(
        color(get("primary", "foreground"), "primary.foreground")?,
        color(get("primary", "background"), "primary.background")?,
        ansi,
        optional(get("cursor", "cursor")),
        optional(get("selection", "background")),
    );
    Ok(Parsed {
        name: None,
        palette,
    })
}
