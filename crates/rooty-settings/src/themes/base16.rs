//! Base16 YAML (`scheme`, `base00`–`base0F`), mapped like the Base16 shell scripts.

use yaml_rust2::{Yaml, YamlLoader};

use super::{ImportError, Palette, Parsed, Rgb, color};

/// Base16 shell mapping: ANSI index → base key.
const MAP: [&str; 16] = [
    "base00", "base08", "base0B", "base0A", "base0D", "base0E", "base0C", "base05", "base03",
    "base08", "base0B", "base0A", "base0D", "base0E", "base0C", "base07",
];

pub(super) fn parse(bytes: &[u8]) -> Result<Parsed, ImportError> {
    let text = std::str::from_utf8(bytes).map_err(|e| ImportError::Parse(e.to_string()))?;
    let docs = YamlLoader::load_from_str(text).map_err(|e| ImportError::Parse(e.to_string()))?;
    let doc = docs
        .first()
        .ok_or_else(|| ImportError::Parse("empty file".into()))?;
    let get = |k: &str| match &doc[k] {
        Yaml::String(s) => Some(s.clone()),
        Yaml::Integer(i) => Some(i.to_string()),
        _ => None,
    };
    let name = get("scheme").ok_or_else(|| ImportError::Missing("scheme".into()))?;
    let base = |k: &str| color(get(k).as_deref(), k);
    for k in ["base01", "base02", "base04", "base06", "base09", "base0F"] {
        base(k)?;
    }
    let mut ansi = [Rgb(0, 0, 0); 16];
    for (i, slot) in ansi.iter_mut().enumerate() {
        *slot = base(MAP[i])?;
    }
    let palette = Palette::new(
        base("base05")?,
        base("base00")?,
        ansi,
        None,
        Some(base("base02")?),
    );
    Ok(Parsed {
        name: Some(name),
        palette,
    })
}
