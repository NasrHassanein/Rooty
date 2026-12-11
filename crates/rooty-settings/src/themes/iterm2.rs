//! iTerm2 `.itermcolors` (XML plist of color dictionaries with 0–1 components).

use super::{ImportError, Palette, Parsed, Rgb};

fn component(d: &plist::Dictionary, key: &str) -> Option<f64> {
    d.get(key).and_then(|v| {
        v.as_real().or_else(|| {
            v.as_signed_integer()
                .and_then(|i| i32::try_from(i).ok())
                .map(f64::from)
        })
    })
}

fn read(root: &plist::Dictionary, key: &str) -> Result<Option<Rgb>, ImportError> {
    let Some(v) = root.get(key) else {
        return Ok(None);
    };
    let d = v
        .as_dictionary()
        .ok_or_else(|| ImportError::BadColor(key.to_owned()))?;
    let rgb = (|| {
        Rgb::from_unit(
            component(d, "Red Component")?,
            component(d, "Green Component")?,
            component(d, "Blue Component")?,
        )
    })();
    rgb.map(Some)
        .ok_or_else(|| ImportError::BadColor(key.to_owned()))
}

fn required(root: &plist::Dictionary, key: &str) -> Result<Rgb, ImportError> {
    read(root, key)?.ok_or_else(|| ImportError::Missing(key.to_owned()))
}

pub(super) fn parse(bytes: &[u8]) -> Result<Parsed, ImportError> {
    let value =
        plist::Value::from_reader_xml(bytes).map_err(|e| ImportError::Parse(e.to_string()))?;
    let root = value
        .as_dictionary()
        .ok_or_else(|| ImportError::Parse("not a color dictionary".into()))?;
    let mut ansi = [Rgb(0, 0, 0); 16];
    for (i, slot) in ansi.iter_mut().enumerate() {
        *slot = required(root, &format!("Ansi {i} Color"))?;
    }
    let palette = Palette::new(
        required(root, "Foreground Color")?,
        required(root, "Background Color")?,
        ansi,
        read(root, "Cursor Color").ok().flatten(),
        read(root, "Selection Color").ok().flatten(),
    );
    Ok(Parsed {
        name: None,
        palette,
    })
}
