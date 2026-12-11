//! T082: built-in themes meet the text contrast (FR-010b) in light and dark; the four import
//! formats parse; invalid files are rejected with a reason; the internal file round-trips;
//! slugs are unique (FR-017g; contracts/theme-file.md).
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use rooty_settings::themes::{
    Format, ImportError, MAX_IMPORT_BYTES, Rgb, Source, Theme, builtins, import, slug,
};

fn fixture(name: &str) -> (PathBuf, Vec<u8>) {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/themes")
        .join(name);
    let bytes = std::fs::read(&p).unwrap();
    (p, bytes)
}

fn none(_: &str) -> bool {
    false
}

const RED_ALERT_ANSI_1: Rgb = Rgb(0xcc, 0, 0);

#[test]
fn built_in_themes_meet_text_contrast() {
    let themes = builtins();
    assert!((4..=6).contains(&themes.len()));
    assert_eq!(themes[0].id, "rooty-classic");
    for t in &themes {
        assert!(t.id.starts_with("rooty-") && t.source == Source::BuiltIn);
        assert_ne!(t.light, t.dark, "{}: light and dark differ", t.id);
        for (mode, p) in [("light", &t.light), ("dark", &t.dark)] {
            let fg = p.foreground.contrast(p.background);
            assert!(fg >= 4.5, "{} {mode}: text contrast {fg:.2}", t.id);
            // Colored text (not the black/white/grey slots) at least 3:1.
            for i in [1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14] {
                let c = p.ansi[i].contrast(p.background);
                assert!(c >= 3.0, "{} {mode}: ansi {i} contrast {c:.2}", t.id);
            }
        }
    }
}

#[test]
fn every_format_imports() {
    let (p, b) = fixture("Red Alert.itermcolors");
    let t = import(&p, &b, &none).unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!(
        (t[0].id.as_str(), t[0].name.as_str()),
        ("imported:red-alert", "Red Alert"),
        "named from the file"
    );
    assert_eq!(t[0].source, Source::Imported(Format::Iterm2));
    assert_eq!(t[0].light.background, Rgb(0x20, 0, 0));
    assert_eq!(
        t[0].light.cursor,
        Rgb(0xff, 0xff, 0xff),
        "given cursor kept"
    );
    assert_eq!(t[0].light.ansi[1], RED_ALERT_ANSI_1);
    assert_eq!(
        t[0].light, t[0].dark,
        "imported themes use the same colors in both modes"
    );

    let (p, b) = fixture("one.json");
    let t = import(&p, &b, &none).unwrap();
    assert_eq!(t[0].name, "Campbell Night");
    assert_eq!(t[0].light.cursor, t[0].light.foreground, "derived cursor");
    assert_eq!(
        t[0].light.selection,
        Rgb(0xe0, 0xe0, 0xe0).over(Rgb(0x20, 0, 0), 0.3),
        "derived selection"
    );

    let (p, b) = fixture("several.json");
    let ids: Vec<String> = import(&p, &b, &|id| id == "imported:beta")
        .unwrap()
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(
        ids,
        ["imported:alpha", "imported:beta-2", "imported:alpha-2"],
        "one theme per scheme, unique ids"
    );

    let (p, b) = fixture("ocean.yaml");
    let t = import(&p, &b, &none).unwrap();
    assert_eq!(t[0].name, "Ocean Test");
    let pal = &t[0].light;
    assert_eq!(
        (pal.background, pal.foreground),
        (Rgb(0x20, 0, 0), Rgb(0xe0, 0xe0, 0xe0)),
        "base00 / base05"
    );
    assert_eq!(pal.ansi[1], RED_ALERT_ANSI_1, "base08 is red");
    assert_eq!(pal.ansi[8], Rgb(0x55, 0x57, 0x53), "base03 is bright black");

    let (p, b) = fixture("alacritty.toml");
    let t = import(&p, &b, &none).unwrap();
    assert_eq!(t[0].name, "alacritty", "no name in the file: the file name");
    assert_eq!(t[0].light.background, Rgb(0x20, 0, 0), "0x colors accepted");
    assert_eq!(t[0].light.ansi[9], Rgb(0xef, 0x29, 0x29));
}

#[test]
fn invalid_files_are_rejected_with_a_reason() {
    let (_, json) = fixture("one.json");
    assert_eq!(
        import(Path::new("x.conf"), &json, &none),
        Err(ImportError::UnknownExtension)
    );
    assert_eq!(
        import(
            Path::new("x.json"),
            &vec![b' '; MAX_IMPORT_BYTES + 1],
            &none
        ),
        Err(ImportError::TooLarge)
    );
    assert!(matches!(
        import(Path::new("x.json"), b"{not json", &none),
        Err(ImportError::Parse(_))
    ));
    let text = String::from_utf8(json).unwrap();
    let missing = text.replace("\"brightCyan\"", "\"other\"");
    assert_eq!(
        import(Path::new("x.json"), missing.as_bytes(), &none),
        Err(ImportError::Missing("brightCyan".into()))
    );
    let bad = text.replace("\"#cc0000\"", "\"#zz0000\"");
    assert_eq!(
        import(Path::new("x.json"), bad.as_bytes(), &none),
        Err(ImportError::BadColor("red".into()))
    );
    let (_, yaml) = fixture("ocean.yaml");
    let yaml = String::from_utf8(yaml).unwrap().replace("base0F", "baseXX");
    assert_eq!(
        import(Path::new("x.yaml"), yaml.as_bytes(), &none),
        Err(ImportError::Missing("base0F".into()))
    );
    assert!(matches!(
        import(Path::new("x.itermcolors"), b"<plist>", &none),
        Err(ImportError::Parse(_))
    ));
    assert_eq!(
        import(Path::new("x.toml"), b"[window]\nopacity = 1.0\n", &none),
        Err(ImportError::Missing("colors".into()))
    );
    assert_eq!(
        ImportError::Missing("red".into()).message().0,
        "theme-error-missing"
    );
}

#[test]
fn the_internal_file_round_trips() {
    let (p, b) = fixture("Red Alert.itermcolors");
    let theme = import(&p, &b, &none).unwrap().remove(0);
    let text = toml::to_string(&theme.to_table()).unwrap();
    assert!(text.contains("schema_version = 1") && text.contains("source = \"iterm2\""));
    let back = Theme::from_table("red-alert", &text.parse().unwrap()).unwrap();
    assert_eq!(back, theme);
}

#[test]
fn slugs_are_lowercase_ascii() {
    assert_eq!(slug("Red Alert"), "red-alert");
    assert_eq!(slug("  Solarized (Dark) v2!"), "solarized-dark-v2");
    assert_eq!(slug("日本"), "theme");
}

#[test]
fn imported_themes_are_stored_and_listed_after_the_built_ins() {
    let dir = tempfile::tempdir().unwrap();
    let (p, b) = fixture("Red Alert.itermcolors");
    let theme = import(&p, &b, &none).unwrap().remove(0);
    rooty_settings::themes::save_imported(dir.path(), &theme).unwrap();
    std::fs::write(dir.path().join("broken.toml"), "name = 1").unwrap();
    let lib = rooty_settings::themes::library(dir.path(), std::time::SystemTime::now());
    let ids: Vec<&str> = lib.themes.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids.len(), builtins().len() + 1, "{ids:?}");
    assert_eq!(lib.get(&theme.id), Some(&theme));
    assert_eq!(
        lib.get("rooty-classic").unwrap().name,
        builtins()[0].name,
        "built-in wins"
    );
    assert_eq!(lib.skipped.len(), 1);
    assert_eq!(lib.skipped[0].0, "broken");
}
