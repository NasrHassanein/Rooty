//! Windows Terminal color schemes (`.json`): one scheme object, or `{ "schemes": [...] }`.

use serde_json::Value;

use super::{ImportError, Palette, Parsed, ansi_from, color, optional};

const ANSI_KEYS: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "purple",
    "cyan",
    "white",
    "brightBlack",
    "brightRed",
    "brightGreen",
    "brightYellow",
    "brightBlue",
    "brightPurple",
    "brightCyan",
    "brightWhite",
];

fn scheme(v: &Value) -> Result<Parsed, ImportError> {
    let get = |k: &str| v.get(k).and_then(Value::as_str);
    let name = get("name")
        .ok_or_else(|| ImportError::Missing("name".into()))?
        .to_owned();
    let ansi = ansi_from(|i| get(ANSI_KEYS[i]), |i| ANSI_KEYS[i].to_owned())?;
    let palette = Palette::new(
        color(get("foreground"), "foreground")?,
        color(get("background"), "background")?,
        ansi,
        optional(get("cursorColor")),
        optional(get("selectionBackground")),
    );
    Ok(Parsed {
        name: Some(name),
        palette,
    })
}

pub(super) fn parse(bytes: &[u8]) -> Result<Vec<Parsed>, ImportError> {
    let v: Value = serde_json::from_slice(bytes).map_err(|e| ImportError::Parse(e.to_string()))?;
    match v.get("schemes").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => list.iter().map(scheme).collect(),
        Some(_) => Err(ImportError::Missing("schemes".into())),
        None => Ok(vec![scheme(&v)?]),
    }
}
