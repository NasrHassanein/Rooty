//! One config file as a list of lines that re-emits byte-for-byte, with a typed view of each
//! line (data-model.md `ConfigSource`, `ParseProblem`).

use std::ops::Range;
use std::path::{Path, PathBuf};

use rooty_fsutil::{ContentHash, hash_bytes};

use crate::keywords::is_known;
use crate::lexer::{BOM, Ending, SplitError, split_args, split_lines};

/// Prefix of a tag comment line (contracts/tag-comment.md).
pub const TAG_PREFIX: &str = "#rooty:tags";
/// Longest tag name.
pub const MAX_TAG_CHARS: usize = 64;

/// How serious a problem is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The line is ignored or a value is not used; everything else works.
    Warning,
    /// The line cannot be parsed at all.
    Error,
}

/// A problem found while reading the config (FR-006).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseProblem {
    /// File the problem is in.
    pub path: PathBuf,
    /// 1-based line number.
    pub line_number: usize,
    /// Severity.
    pub severity: Severity,
    /// Fluent message ID.
    pub message_id: &'static str,
    /// Message arguments.
    pub args: Vec<(&'static str, String)>,
}

impl ParseProblem {
    /// A warning.
    #[must_use]
    pub fn warning(path: &Path, line_number: usize, message_id: &'static str) -> Self {
        Self {
            path: path.to_owned(),
            line_number,
            severity: Severity::Warning,
            message_id,
            args: Vec::new(),
        }
    }

    /// Adds an argument.
    #[must_use]
    pub fn arg(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.args.push((name, value.into()));
        self
    }
}

/// A `keyword args…` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directive {
    /// Keyword as written.
    pub keyword: String,
    /// Keyword in lower case, for comparisons.
    pub key: String,
    /// Arguments after quote removal.
    pub args: Vec<String>,
    /// Byte range of the keyword in the line text.
    pub keyword_span: Range<usize>,
}

/// What a line is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    /// Empty or whitespace only.
    Blank,
    /// `# …`.
    Comment,
    /// `#rooty:tags …` with the normalized tags.
    TagComment(Vec<String>),
    /// A directive.
    Directive(Directive),
    /// Cannot be parsed (for example an unterminated quote).
    Unparseable,
}

/// One line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Text without the terminator (and without the BOM on the first line).
    pub text: String,
    /// Terminator.
    pub ending: Ending,
    /// Typed view.
    pub kind: LineKind,
}

/// Line ending style of a file, from its first terminated line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnding {
    /// `\n`.
    Lf,
    /// `\r\n`.
    CrLf,
}

/// One parsed file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigSource {
    /// Path as given (canonical when read through a `ConfigSet`).
    pub path: PathBuf,
    /// All lines.
    pub lines: Vec<Line>,
    /// Hash of the bytes read.
    pub content_hash: ContentHash,
    /// Line ending style.
    pub line_ending: LineEnding,
    /// The file starts with a UTF-8 BOM.
    pub has_bom: bool,
    /// The file was read-only when read (checked again right before every write).
    pub read_only: bool,
    /// Problems in this file.
    pub problems: Vec<ParseProblem>,
    /// The original bytes when they are not valid UTF-8; such a file is never written.
    pub invalid_utf8: Option<Vec<u8>>,
}

/// Normalizes the tags of a tag line: trim, drop empty, de-duplicate case-insensitively
/// keeping the first spelling. Returns the tags and the names longer than
/// [`MAX_TAG_CHARS`], which are dropped.
#[must_use]
pub fn normalize_tags(list: &str) -> (Vec<String>, Vec<String>) {
    let mut tags: Vec<String> = Vec::new();
    let mut too_long = Vec::new();
    for t in list.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        if t.chars().count() > MAX_TAG_CHARS {
            too_long.push(t.to_owned());
        } else if !tags.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
            tags.push(t.to_owned());
        }
    }
    (tags, too_long)
}

/// The tag list of a tag line, or `None` for any other line.
#[must_use]
pub fn tag_line_list(text: &str) -> Option<&str> {
    let rest = text
        .trim_start_matches([' ', '\t'])
        .strip_prefix(TAG_PREFIX)?;
    match rest.chars().next() {
        None => Some(""),
        Some(c) if c.is_whitespace() => Some(rest),
        Some(_) => None,
    }
}

fn parse_line(
    text: &str,
    path: &Path,
    number: usize,
    problems: &mut Vec<ParseProblem>,
) -> LineKind {
    let start = text.len() - text.trim_start_matches([' ', '\t']).len();
    let body = &text[start..];
    if body.trim().is_empty() {
        return LineKind::Blank;
    }
    if let Some(list) = tag_line_list(text) {
        let (tags, too_long) = normalize_tags(list);
        for t in too_long {
            problems
                .push(ParseProblem::warning(path, number, "problem-tag-too-long").arg("tag", t));
        }
        return LineKind::TagComment(tags);
    }
    if body.starts_with('#') {
        return LineKind::Comment;
    }
    let kw_len = body
        .find(|c: char| c.is_whitespace() || c == '=')
        .unwrap_or(body.len());
    let keyword = &body[..kw_len];
    let mut rest = body[kw_len..].trim_start();
    if let Some(r) = rest.strip_prefix('=') {
        rest = r.trim_start();
    }
    let args = match split_args(rest) {
        Ok(a) => a,
        Err(SplitError::UnterminatedQuote) => {
            let mut p = ParseProblem::warning(path, number, "problem-unterminated-quote")
                .arg("keyword", keyword);
            p.severity = Severity::Error;
            problems.push(p);
            return LineKind::Unparseable;
        }
    };
    let key = keyword.to_lowercase();
    if keyword.is_empty() {
        let mut p = ParseProblem::warning(path, number, "problem-unparseable");
        p.severity = Severity::Error;
        problems.push(p);
        return LineKind::Unparseable;
    }
    if !is_known(&key) {
        problems.push(
            ParseProblem::warning(path, number, "problem-unknown-keyword").arg("keyword", keyword),
        );
    } else if args.is_empty() {
        problems.push(
            ParseProblem::warning(path, number, "problem-missing-argument").arg("keyword", keyword),
        );
    } else if key == "port" && args[0].parse::<u16>().map_or(true, |p| p == 0) {
        problems.push(
            ParseProblem::warning(path, number, "problem-bad-value")
                .arg("keyword", keyword)
                .arg("value", args[0].clone()),
        );
    }
    LineKind::Directive(Directive {
        keyword: keyword.to_owned(),
        key,
        args,
        keyword_span: start..start + kw_len,
    })
}

impl ConfigSource {
    /// Parses `bytes` read from `path`.
    #[must_use]
    pub fn parse(path: &Path, bytes: &[u8]) -> Self {
        let content_hash = hash_bytes(bytes);
        let (text, invalid_utf8) = match std::str::from_utf8(bytes) {
            Ok(t) => (std::borrow::Cow::Borrowed(t), None),
            Err(_) => (String::from_utf8_lossy(bytes), Some(bytes.to_vec())),
        };
        let (has_bom, body) = match text.strip_prefix(BOM) {
            Some(b) => (true, b),
            None => (false, text.as_ref()),
        };
        let mut problems = Vec::new();
        let lines: Vec<Line> = split_lines(body)
            .into_iter()
            .enumerate()
            .map(|(i, (t, ending))| Line {
                text: t.to_owned(),
                ending,
                kind: parse_line(t, path, i + 1, &mut problems),
            })
            .collect();
        let line_ending = match lines.iter().map(|l| l.ending).find(|e| *e != Ending::None) {
            Some(Ending::CrLf) => LineEnding::CrLf,
            _ => LineEnding::Lf,
        };
        Self {
            path: path.to_owned(),
            lines,
            content_hash,
            line_ending,
            has_bom,
            read_only: false,
            problems,
            invalid_utf8,
        }
    }

    /// Reads and parses a file.
    ///
    /// # Errors
    /// The file cannot be read.
    pub fn read(path: &Path) -> std::io::Result<Self> {
        let mut s = Self::parse(path, &std::fs::read(path)?);
        s.read_only = std::fs::metadata(path)?.permissions().readonly();
        Ok(s)
    }

    /// The file's bytes, reproduced exactly from the lines.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        if let Some(original) = &self.invalid_utf8 {
            return original.clone();
        }
        let mut out = String::new();
        if self.has_bom {
            out.push_str(BOM);
        }
        for l in &self.lines {
            out.push_str(&l.text);
            out.push_str(l.ending.as_str());
        }
        out.into_bytes()
    }
}
