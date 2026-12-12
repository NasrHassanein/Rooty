//! T161: no hard-coded user-facing text in `src/`, and every message id written as a
//! literal in the code exists in the English catalogue (FR-010c).
#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn all_sources() -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    files
        .into_iter()
        .map(|p| {
            let text = fs::read_to_string(&p).unwrap();
            (p, text)
        })
        .collect()
}

fn catalogue() -> String {
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("locales/en-US/rooty.ftl"))
        .unwrap()
}

/// The string literals that directly follow `call` (for example `.label("`).
fn literals_after<'a>(text: &'a str, call: &str) -> Vec<&'a str> {
    text.match_indices(call)
        .filter_map(|(i, _)| {
            let rest = &text[i + call.len()..];
            rest.find('"').map(|end| &rest[..end])
        })
        .collect()
}

#[test]
fn every_literal_message_id_exists() {
    let ftl = catalogue();
    let defined = |id: &str| {
        ftl.lines()
            .any(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == id))
    };
    let mut missing = Vec::new();
    let mut checked = 0;
    for (path, text) in all_sources() {
        for call in ["tr(\"", "tr_text(\""] {
            for id in literals_after(&text, call) {
                checked += 1;
                if !defined(id) {
                    missing.push(format!("{}: {id}", path.display()));
                }
            }
        }
    }
    assert!(checked > 50, "the scan found only {checked} message ids");
    assert!(
        missing.is_empty(),
        "unknown message ids:\n{}",
        missing.join("\n")
    );
}

#[test]
fn no_prose_is_written_into_views() {
    // Text drawn on screen must come from the catalogue. A literal made only of symbols
    // or digits (for example a glyph) is allowed.
    let calls = [
        ".label(\"",
        ".title(\"",
        ".placeholder(\"",
        ".tooltip(\"",
        ".child(\"",
    ];
    let mut found = Vec::new();
    for (path, text) in all_sources() {
        for call in calls {
            for lit in literals_after(&text, call) {
                if lit.chars().any(char::is_alphabetic) {
                    found.push(format!("{}: {call}{lit}\")", path.display()));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "hard-coded user-facing text:\n{}",
        found.join("\n")
    );
}
