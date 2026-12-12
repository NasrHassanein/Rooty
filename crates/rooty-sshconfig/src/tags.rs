//! Editing `#rooty:tags` lines (contracts/tag-comment.md; FR-013, FR-013c). Every edit
//! changes only tag lines; all other bytes, the line-ending style and the BOM are kept.

use crate::lexer::{BOM, Ending};
use crate::parser::{ConfigSource, LineEnding, LineKind, MAX_TAG_CHARS, TAG_PREFIX, tag_line_list};

/// Why a tag name is not allowed (data-model.md `Tag.name`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagNameError {
    /// Nothing but spaces.
    Empty,
    /// More than [`MAX_TAG_CHARS`] characters.
    TooLong,
    /// Contains a comma or a line break.
    BadChar,
}

impl TagNameError {
    /// Fluent id of the message.
    #[must_use]
    pub fn message_id(self) -> &'static str {
        match self {
            Self::Empty => "tag-error-empty",
            Self::TooLong => "tag-error-too-long",
            Self::BadChar => "tag-error-bad-char",
        }
    }
}

/// Why a block's tags cannot be edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagEditError {
    /// The file is not valid UTF-8; Rooty never writes such a file.
    NotUtf8,
    /// The given 0-based line is not a `Host` line.
    NotHostLine(usize),
}

/// Trims a tag name and checks it.
///
/// # Errors
/// The name is empty, too long, or has a comma or line break.
pub fn validate_tag(name: &str) -> Result<String, TagNameError> {
    let t = name.trim();
    if t.is_empty() {
        Err(TagNameError::Empty)
    } else if t.contains([',', '\r', '\n']) {
        Err(TagNameError::BadChar)
    } else if t.chars().count() > MAX_TAG_CHARS {
        Err(TagNameError::TooLong)
    } else {
        Ok(t.to_owned())
    }
}

/// `#rooty:tags a, b` (without indent or terminator).
#[must_use]
pub fn tag_line(tags: &[String]) -> String {
    format!("{TAG_PREFIX} {}", tags.join(", "))
}

fn indent_of(text: &str) -> &str {
    &text[..text.len() - text.trim_start_matches([' ', '\t']).len()]
}

fn is_block_start(kind: &LineKind) -> bool {
    matches!(kind, LineKind::Directive(d) if d.key == "host" || d.key == "match")
}

/// Lines as editable `(text, ending)` pairs.
type Draft = Vec<(String, Ending)>;

impl ConfigSource {
    fn draft(&self) -> Result<Draft, TagEditError> {
        if self.invalid_utf8.is_some() {
            return Err(TagEditError::NotUtf8);
        }
        Ok(self
            .lines
            .iter()
            .map(|l| (l.text.clone(), l.ending))
            .collect())
    }

    fn with_draft(&self, draft: &Draft) -> Self {
        let mut out = String::new();
        if self.has_bom {
            out.push_str(BOM);
        }
        for (text, ending) in draft {
            out.push_str(text);
            out.push_str(ending.as_str());
        }
        let mut s = Self::parse(&self.path, out.as_bytes());
        s.read_only = self.read_only;
        s
    }

    fn eol(&self) -> Ending {
        match self.line_ending {
            LineEnding::Lf => Ending::Lf,
            LineEnding::CrLf => Ending::CrLf,
        }
    }

    /// 0-based lines after `header` up to the next `Host`/`Match` line or the end.
    fn block_range(&self, header: usize) -> std::ops::Range<usize> {
        let start = (header + 1).min(self.lines.len());
        let end = self.lines[start..]
            .iter()
            .position(|l| is_block_start(&l.kind))
            .map_or(self.lines.len(), |i| start + i);
        start..end
    }

    /// Tags of the block whose `Host` line is the 0-based line `header`, merged from all
    /// its tag lines.
    #[must_use]
    pub fn block_tags(&self, header: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for l in &self.lines[self.block_range(header)] {
            if let LineKind::TagComment(list) = &l.kind {
                for t in list {
                    if !out.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                        out.push(t.clone());
                    }
                }
            }
        }
        out
    }

    /// This file with the tags of the block at the 0-based `header` line set to `tags`
    /// (already validated, in the user's order). The first tag line is replaced and the
    /// others removed; a new line goes right after the `Host` line with the block's
    /// indentation; no tags removes the lines.
    ///
    /// # Errors
    /// The file is not UTF-8, or `header` is not a `Host` line.
    pub fn with_block_tags(&self, header: usize, tags: &[String]) -> Result<Self, TagEditError> {
        let is_host = self
            .lines
            .get(header)
            .is_some_and(|l| matches!(&l.kind, LineKind::Directive(d) if d.key == "host"));
        if !is_host {
            return Err(TagEditError::NotHostLine(header));
        }
        let mut draft = self.draft()?;
        let range = self.block_range(header);
        let tag_lines: Vec<usize> = range
            .clone()
            .filter(|&i| matches!(self.lines[i].kind, LineKind::TagComment(_)))
            .collect();
        let new_text = (!tags.is_empty()).then(|| tag_line(tags));
        if let Some((&first, rest)) = tag_lines.split_first() {
            for &i in rest.iter().rev() {
                draft.remove(i);
            }
            match new_text {
                Some(t) => draft[first].0 = format!("{}{t}", indent_of(&self.lines[first].text)),
                None => {
                    draft.remove(first);
                }
            }
        } else if let Some(t) = new_text {
            let indent = range
                .clone()
                .find(|&i| matches!(self.lines[i].kind, LineKind::Directive(_)))
                .map_or("", |i| indent_of(&self.lines[i].text));
            let ending = if draft[header].1 == Ending::None {
                draft[header].1 = self.eol();
                Ending::None
            } else {
                self.eol()
            };
            draft.insert(header + 1, (format!("{indent}{t}"), ending));
        }
        Ok(self.with_draft(&draft))
    }

    /// This file with tag `from` (any case) renamed to `to` in every tag line, or removed
    /// when `to` is `None`; a line left empty is removed. Renaming onto a tag the line
    /// already has merges the two. Returns `None` when no line has the tag or the file is
    /// not UTF-8.
    #[must_use]
    pub fn with_tag_renamed(&self, from: &str, to: Option<&str>) -> Option<Self> {
        let mut draft = self.draft().ok()?;
        let from_key = from.trim().to_lowercase();
        let mut changed = false;
        for i in (0..self.lines.len()).rev() {
            let text = &self.lines[i].text;
            let Some(list) = tag_line_list(text) else {
                continue;
            };
            let names: Vec<&str> = list
                .split(',')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .collect();
            if !names.iter().any(|t| t.to_lowercase() == from_key) {
                continue;
            }
            changed = true;
            let mut out: Vec<String> = Vec::new();
            for t in names {
                let t = if t.to_lowercase() == from_key {
                    match to {
                        Some(n) => n,
                        None => continue,
                    }
                } else {
                    t
                };
                if !out.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
                    out.push(t.to_owned());
                }
            }
            if out.is_empty() {
                draft.remove(i);
            } else {
                draft[i].0 = format!("{}{}", indent_of(text), tag_line(&out));
            }
        }
        changed.then(|| self.with_draft(&draft))
    }
}
