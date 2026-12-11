//! Concrete hosts from `Host` blocks (data-model.md `Host`, `Tag`; FR-003, FR-004, FR-016c).

use std::collections::HashMap;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use rooty_sshconfig::pattern::is_wildcard;
use rooty_sshconfig::{
    BlockKind, ConfigSet, EffectiveSettings, HostKeyPolicy, LineKind, ParseProblem, Resolver,
};

/// A tag: display name plus the lower-case key used for equality and grouping.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Tag {
    /// As first written.
    pub name: String,
    /// Lower-case name.
    pub key: String,
}

impl Tag {
    /// A tag from its display name.
    #[must_use]
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            key: name.to_lowercase(),
        }
    }
}

/// Where a host is defined (tags are written there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostSource {
    /// File of the `Host` line.
    pub path: PathBuf,
    /// 1-based lines of the block in that file, from the `Host` line.
    pub lines: RangeInclusive<usize>,
}

/// A connectable host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// First alias of the defining block.
    pub id: String,
    /// Concrete names of the defining block (at least one).
    pub aliases: Vec<String>,
    /// Effective settings for `id`.
    pub effective: EffectiveSettings,
    /// Tags from the block's `#rooty:tags` lines.
    pub tags: Vec<Tag>,
    /// Defining block.
    pub source: HostSource,
    /// A `Match` block could apply: some settings are decided at connect time.
    pub match_dependent: bool,
    /// From the effective settings (FR-016c).
    pub host_key_policy: HostKeyPolicy,
    /// The `Host` line also has wildcard or negated patterns; its tags apply only to the
    /// concrete names (FR-013c).
    pub shares_block_with_patterns: bool,
}

/// Hosts and every problem found while reading.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Inventory {
    /// Hosts in config order.
    pub hosts: Vec<Host>,
    /// Config problems plus duplicate aliases.
    pub problems: Vec<ParseProblem>,
}

impl Inventory {
    /// Builds the inventory. The first definition of an alias wins (OpenSSH rule); later
    /// ones are reported.
    #[must_use]
    pub fn from_config(set: &ConfigSet) -> Self {
        let mut problems: Vec<ParseProblem> = set.problems().cloned().collect();
        let mut seen: HashMap<String, (PathBuf, usize)> = HashMap::new();
        let mut hosts = Vec::new();
        let resolver = Resolver::new(set);
        for block in &set.blocks {
            let (BlockKind::Host { patterns }, Some(header)) = (&block.kind, block.header) else {
                continue;
            };
            let path = set.sources[header.source].path.clone();
            let line = header.line + 1;
            let mut aliases = Vec::new();
            for p in patterns.iter().filter(|p| !is_wildcard(p)) {
                let key = p.to_lowercase();
                if let Some((first_path, first_line)) = seen.get(&key) {
                    let id = if *first_path == path {
                        "problem-duplicate-alias"
                    } else {
                        "problem-duplicate-alias-elsewhere"
                    };
                    let mut pr = ParseProblem::warning(&path, line, id)
                        .arg("alias", p.clone())
                        .arg("first_line", first_line.to_string());
                    if *first_path != path {
                        pr = pr.arg("first_file", first_path.display().to_string());
                    }
                    problems.push(pr);
                } else if !aliases.iter().any(|a: &String| a.to_lowercase() == key) {
                    seen.insert(key, (path.clone(), line));
                    aliases.push(p.clone());
                }
            }
            let Some(id) = aliases.first().cloned() else {
                continue;
            };
            let mut tags: Vec<Tag> = Vec::new();
            let mut last = header.line;
            for r in block.lines.iter().filter(|r| r.source == header.source) {
                last = last.max(r.line);
                if let LineKind::TagComment(list) = &set.line(*r).kind {
                    for t in list {
                        if !tags.iter().any(|x| x.key == t.to_lowercase()) {
                            tags.push(Tag::new(t));
                        }
                    }
                }
            }
            let settings = resolver.resolve(&id);
            hosts.push(Host {
                host_key_policy: settings.host_key_policy(),
                id,
                aliases,
                effective: settings.effective,
                tags,
                source: HostSource {
                    path,
                    lines: line..=last + 1,
                },
                match_dependent: settings.match_dependent,
                shares_block_with_patterns: patterns.iter().any(|p| is_wildcard(p)),
            });
        }
        Self { hosts, problems }
    }

    /// The host with this id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Host> {
        self.hosts.iter().find(|h| h.id == id)
    }
}
