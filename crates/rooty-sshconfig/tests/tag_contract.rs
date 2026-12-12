//! T108: the `#rooty:tags` comment contract — parse, normalize, write, mixed wildcard
//! blocks, CRLF and BOM kept (contracts/tag-comment.md; FR-013, FR-013c).
#![allow(clippy::unwrap_used)]

use std::path::Path;

use rooty_sshconfig::tags::{TagEditError, TagNameError, validate_tag};
use rooty_sshconfig::{ConfigSource, LineKind};

fn src(text: &str) -> ConfigSource {
    ConfigSource::parse(Path::new("/x/config"), text.as_bytes())
}

fn text(s: &ConfigSource) -> String {
    String::from_utf8(s.to_bytes()).unwrap()
}

fn tags(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn contract_examples_parse() {
    let cases: [(&str, Option<&[&str]>); 5] = [
        ("#rooty:tags prod, web", Some(&["prod", "web"])),
        ("  #rooty:tags  Prod,web,, prod ", Some(&["Prod", "web"])),
        ("#rooty:tags", Some(&[])),
        ("# rooty:tags prod", None),
        ("#rooty:tagsprod", None),
    ];
    for (line, want) in cases {
        let s = src(&format!("Host a\n{line}\n"));
        match (&s.lines[1].kind, want) {
            (LineKind::TagComment(got), Some(w)) => assert_eq!(got, &tags(w), "{line}"),
            (LineKind::Comment, None) => {}
            (k, w) => panic!("{line}: {k:?} vs {w:?}"),
        }
    }
}

#[test]
fn block_tags_merge_every_tag_line_of_the_block() {
    let s = src("Host a\n  #rooty:tags x\n  User u\n  #rooty:tags y, X\nHost b\n  #rooty:tags z\n");
    assert_eq!(s.block_tags(0), tags(&["x", "y"]));
    assert_eq!(s.block_tags(4), tags(&["z"]));
}

#[test]
fn adding_tags_inserts_one_line_after_the_host_line_with_the_block_indent() {
    let s = src("# top\nHost a\n    User u\n\nHost b\n  Port 2\n");
    let out = s.with_block_tags(1, &tags(&["prod", "web"])).unwrap();
    assert_eq!(
        text(&out),
        "# top\nHost a\n    #rooty:tags prod, web\n    User u\n\nHost b\n  Port 2\n"
    );
    let out = s.with_block_tags(4, &tags(&["db"])).unwrap();
    assert_eq!(
        text(&out),
        "# top\nHost a\n    User u\n\nHost b\n  #rooty:tags db\n  Port 2\n"
    );
}

#[test]
fn a_block_without_directives_gets_an_unindented_line() {
    let s = src("Host a\nHost b\n");
    let out = s.with_block_tags(0, &tags(&["x"])).unwrap();
    assert_eq!(text(&out), "Host a\n#rooty:tags x\nHost b\n");
}

#[test]
fn last_line_without_terminator_is_handled() {
    let s = src("Host a");
    let out = s.with_block_tags(0, &tags(&["x"])).unwrap();
    assert_eq!(text(&out), "Host a\n#rooty:tags x");
}

#[test]
fn replacing_keeps_the_first_tag_line_and_removes_the_others() {
    let s = src("Host a\n\t#rooty:tags x\n  User u\n  #rooty:tags y\n# after\n");
    let out = s.with_block_tags(0, &tags(&["y", "z"])).unwrap();
    assert_eq!(
        text(&out),
        "Host a\n\t#rooty:tags y, z\n  User u\n# after\n"
    );
}

#[test]
fn removing_the_last_tag_removes_the_line() {
    let s = src("Host a\n  #rooty:tags x\n  User u\n");
    let out = s.with_block_tags(0, &[]).unwrap();
    assert_eq!(text(&out), "Host a\n  User u\n");
}

#[test]
fn only_tag_lines_change() {
    let original = "Host a   # trailing\n  HostName  =  a.example.com\n\n  # note\n  User u\nHost *\n  User z\n";
    let s = src(original);
    let out = s.with_block_tags(0, &tags(&["t"])).unwrap();
    let written = text(&out);
    let mut lines: Vec<&str> = written.split_inclusive('\n').collect();
    assert_eq!(lines.remove(1), "  #rooty:tags t\n");
    assert_eq!(lines.concat(), original);
}

#[test]
fn crlf_and_bom_are_kept() {
    let s = ConfigSource::parse(
        Path::new("/x/config"),
        b"\xEF\xBB\xBFHost a\r\n  User u\r\n",
    );
    let out = s.with_block_tags(0, &tags(&["x"])).unwrap();
    assert_eq!(
        out.to_bytes(),
        b"\xEF\xBB\xBFHost a\r\n  #rooty:tags x\r\n  User u\r\n"
    );
    assert!(out.has_bom);
}

#[test]
fn mixed_wildcard_blocks_are_written_in_place() {
    let s = src("Host web1 web2 *.prod !db.prod\n  User u\n");
    let out = s.with_block_tags(0, &tags(&["web"])).unwrap();
    assert_eq!(
        text(&out),
        "Host web1 web2 *.prod !db.prod\n  #rooty:tags web\n  User u\n"
    );
}

#[test]
fn only_host_lines_can_be_tagged() {
    let s = src("User x\nMatch all\n  User y\n");
    assert_eq!(
        s.with_block_tags(0, &tags(&["x"])),
        Err(TagEditError::NotHostLine(0))
    );
    assert_eq!(
        s.with_block_tags(1, &tags(&["x"])),
        Err(TagEditError::NotHostLine(1))
    );
    let bad = ConfigSource::parse(Path::new("/x/config"), b"Host a\n\xFF\n");
    assert_eq!(
        bad.with_block_tags(0, &tags(&["x"])),
        Err(TagEditError::NotUtf8)
    );
}

#[test]
fn tag_names_are_validated() {
    assert_eq!(validate_tag("  prod "), Ok("prod".to_owned()));
    assert_eq!(validate_tag("   "), Err(TagNameError::Empty));
    assert_eq!(validate_tag("a,b"), Err(TagNameError::BadChar));
    assert_eq!(validate_tag("a\nb"), Err(TagNameError::BadChar));
    assert_eq!(validate_tag(&"é".repeat(64)), Ok("é".repeat(64)));
    assert_eq!(validate_tag(&"x".repeat(65)), Err(TagNameError::TooLong));
}

#[test]
fn renaming_a_tag_rewrites_every_tag_line_that_has_it() {
    let s = src(
        "Host a\n  #rooty:tags Web, db\nHost b\n    #rooty:tags db,web\nHost c\n  #rooty:tags x\n",
    );
    let out = s.with_tag_renamed("web", Some("frontend")).unwrap();
    assert_eq!(
        text(&out),
        "Host a\n  #rooty:tags frontend, db\nHost b\n    #rooty:tags db, frontend\nHost c\n  #rooty:tags x\n"
    );
    let merged = s.with_tag_renamed("web", Some("DB")).unwrap();
    assert_eq!(
        text(&merged),
        "Host a\n  #rooty:tags DB\nHost b\n    #rooty:tags db\nHost c\n  #rooty:tags x\n",
        "renaming onto an existing tag merges them"
    );
    let deleted = s.with_tag_renamed("x", None).unwrap();
    assert_eq!(
        text(&deleted),
        "Host a\n  #rooty:tags Web, db\nHost b\n    #rooty:tags db,web\nHost c\n"
    );
    assert_eq!(s.with_tag_renamed("nope", None), None, "nothing to change");
}
