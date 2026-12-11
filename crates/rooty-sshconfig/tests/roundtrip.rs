//! T044: parse → print reproduces every file byte-for-byte (FR-007; research R3).
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use proptest::prelude::*;
use rooty_sshconfig::lexer::{split_args, split_lines};
use rooty_sshconfig::{ConfigSource, LineEnding, LineKind};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/configs")
}

#[test]
fn every_fixture_round_trips() {
    let mut files = vec![];
    for dir in [fixtures(), fixtures().join("includes")] {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "conf") {
                files.push(p);
            }
        }
    }
    assert!(files.len() >= 6);
    for f in files {
        let bytes = std::fs::read(&f).unwrap();
        assert_eq!(
            ConfigSource::parse(&f, &bytes).to_bytes(),
            bytes,
            "{}",
            f.display()
        );
    }
}

#[test]
fn bom_and_crlf_are_detected_and_kept() {
    let f = fixtures().join("bom-crlf.conf");
    let src = ConfigSource::read(&f).unwrap();
    assert!(src.has_bom);
    assert_eq!(src.line_ending, LineEnding::CrLf);
    assert!(
        matches!(&src.lines[0].kind, LineKind::Directive(d) if d.key == "host" && d.args == ["bom-host"])
    );
    assert_eq!(src.lines[1].kind, LineKind::TagComment(vec!["bom".into()]));
}

#[test]
fn mixed_endings_and_missing_final_newline() {
    for text in [
        "",
        "\n",
        "Host a",
        "Host a\r\nUser b\n",
        "\r\n\r\n",
        "Host a\n\rUser b",
        "a\rb\n",
    ] {
        let src = ConfigSource::parse(Path::new("x"), text.as_bytes());
        assert_eq!(src.to_bytes(), text.as_bytes(), "{text:?}");
    }
}

#[test]
fn invalid_utf8_is_kept_verbatim() {
    let bytes = b"Host caf\xe9\nUser x\n";
    assert_eq!(ConfigSource::parse(Path::new("x"), bytes).to_bytes(), bytes);
}

#[test]
fn argument_splitting_follows_openssh() {
    assert_eq!(split_args(r#"a "b c" 'd e'"#).unwrap(), ["a", "b c", "d e"]);
    assert_eq!(split_args(r#"x\ y "q\"q""#).unwrap(), ["x y", "q\"q"]);
    assert_eq!(split_args("a # comment").unwrap(), ["a"]);
    assert_eq!(split_args("a#b").unwrap(), ["a#b"]);
    assert!(split_args("\"open").is_err());
    assert_eq!(split_lines("a\r\nb").len(), 2);
}

#[test]
fn equals_sign_and_keyword_case() {
    let src = ConfigSource::parse(Path::new("x"), b"  HOSTNAME=example.com\nPort = 2222\n");
    let LineKind::Directive(d) = &src.lines[0].kind else {
        panic!()
    };
    assert_eq!(
        (d.key.as_str(), d.args.as_slice(), d.keyword_span.clone()),
        ("hostname", &["example.com".to_owned()][..], 2..10)
    );
    let LineKind::Directive(d) = &src.lines[1].kind else {
        panic!()
    };
    assert_eq!(d.args, ["2222"]);
}

proptest! {
    #[test]
    fn any_text_round_trips(text in "(\u{feff})?([ \t]*(Host|User|#rooty:tags|#|Include|Port|=|\"|'|\\\\|[a-z0-9.*!,_-]+| |\t|\r|\n|\r\n|é|🚀))*") {
        let src = ConfigSource::parse(Path::new("x"), text.as_bytes());
        prop_assert_eq!(src.to_bytes(), text.as_bytes());
    }

    #[test]
    fn any_bytes_round_trip(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let src = ConfigSource::parse(Path::new("x"), &bytes);
        prop_assert_eq!(src.to_bytes(), bytes);
    }
}
