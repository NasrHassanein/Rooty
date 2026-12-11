//! T023: Fluent messages, OS-locale formatting, and no literal UI text (FR-010c).
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use fluent_bundle::FluentValue;
use rooty_app::i18n::I18n;

#[test]
fn messages_resolve_with_arguments_plurals_and_attributes() {
    let t = I18n::new(Some("en-US")).unwrap();
    assert_eq!(t.tr("app-title", &[]), "Rooty");
    let one = t.tr(
        "notice-host-key-changed",
        &[
            ("count", FluentValue::from(1)),
            ("hosts", FluentValue::from("web1")),
        ],
    );
    assert_eq!(
        one,
        "The host key of web1 has changed. Do not connect until you have checked why."
    );
    let many = t.tr(
        "notice-could-not-save",
        &[
            ("count", FluentValue::from(2)),
            ("files", FluentValue::from("a, b")),
        ],
    );
    assert!(many.starts_with("Could not save 2 Rooty files."), "{many}");
    let details = t.tr(
        "notice-could-not-save.details",
        &[("files", FluentValue::from("a, b"))],
    );
    assert_eq!(details, "a, b");
}

#[test]
fn missing_message_shows_its_id() {
    let t = I18n::new(None).unwrap();
    assert!(!t.has("no-such-message"));
    assert_eq!(t.tr("no-such-message", &[]), "no-such-message");
    assert_eq!(t.tr("app-title.nope", &[]), "app-title.nope");
}

#[test]
fn other_locales_get_english_words_but_local_number_format() {
    let de = I18n::new(Some("de_DE.UTF-8")).unwrap();
    assert_eq!(de.format_locale().to_string(), "de-DE");
    assert_eq!(de.tr("app-title", &[]), "Rooty");
    assert_eq!(de.integer(1_234_567), "1.234.567");
    assert_eq!(de.decimal(12.5, 1), "12,5");

    let us = I18n::new(Some("en-US")).unwrap();
    assert_eq!(us.integer(1_234_567), "1,234,567");
    assert_eq!(us.decimal(0.25, 2), "0.25");
    assert_eq!(us.decimal(3.0, 1), "3.0");
}

#[test]
fn invalid_locale_falls_back_to_en_us() {
    let t = I18n::new(Some("!!not a locale!!")).unwrap();
    assert_eq!(t.format_locale().to_string(), "en-US");
}

#[test]
fn dates_follow_the_locale_and_offset() {
    let time = UNIX_EPOCH + Duration::from_secs(1_796_984_100); // 2026-12-11 10:15:00 UTC
    let us = I18n::new(Some("en-US")).unwrap().date_time(time, 0);
    let de = I18n::new(Some("de-DE")).unwrap().date_time(time, 3600);
    assert!(
        us.contains("Dec") && us.contains("2026") && us.contains("10:15"),
        "{us}"
    );
    assert!(de.contains("11.12.2026") && de.contains("11:15"), "{de}");
}

#[test]
fn os_locale_works() {
    let t = I18n::for_os().unwrap();
    assert!(!t.integer(1000).is_empty());
    assert!(!t.local_date_time(std::time::SystemTime::now()).is_empty());
}

/// Calls that put text on screen; their first argument must not be a string literal with
/// letters in it. Text comes from `I18n::tr` instead.
const TEXT_CALLS: &[&str] = &[
    ".child(\"",
    "Label::new(\"",
    ".label(\"",
    ".placeholder(\"",
    ".tooltip(\"",
    ".title(\"",
    "aria_label(\"",
    ".description(\"",
];

fn literal_ui_text(src: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (n, line) in src.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        for call in TEXT_CALLS {
            if let Some(at) = code.find(call) {
                let rest = &code[at + call.len()..];
                let literal = rest.split('"').next().unwrap_or("");
                if literal.chars().any(char::is_alphabetic) {
                    found.push(format!("line {}: {}", n + 1, line.trim()));
                }
            }
        }
    }
    found
}

fn rust_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn lint_finds_literal_text_in_ui_calls() {
    let bad = "div().child(\"Connect\")\nLabel::new(\"Hosts\")\n.placeholder(\"Search\")";
    assert_eq!(literal_ui_text(bad).len(), 3);
    let ok = "div().child(t.tr(\"connect\", &[]))\n.child(\"\")\n.child(\"·\") // separator";
    assert_eq!(literal_ui_text(ok).len(), 0);
}

#[test]
fn no_literal_ui_text_in_rooty_app() {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut problems = Vec::new();
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        for p in literal_ui_text(&src) {
            problems.push(format!("{}: {p}", f.display()));
        }
    }
    assert_eq!(
        problems.len(),
        0,
        "UI text must come from Fluent:\n{}",
        problems.join("\n")
    );
}
