//! The main config plus its includes, flattened into blocks in OpenSSH evaluation order
//! (data-model.md `ConfigSet`; FR-002, FR-007a).

use std::path::{Component, Path, PathBuf};

use crate::parser::{ConfigSource, Line, LineKind, ParseProblem};
use crate::pattern::wildcard_match_exact;

/// Deepest `Include` nesting OpenSSH allows.
pub const MAX_INCLUDE_DEPTH: usize = 16;
/// Rooty's backup folder inside the SSH folder; never read as config (FR-007a).
pub const BACKUP_DIR_NAME: &str = rooty_fsutil::BACKUP_DIR_NAME;

/// A line in one of the sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineRef {
    /// Index into [`ConfigSet::sources`].
    pub source: usize,
    /// 0-based line index.
    pub line: usize,
}

/// What starts a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    /// Lines before the first `Host`/`Match`: apply to every host.
    Global,
    /// `Host patterns…`.
    Host {
        /// Patterns as written.
        patterns: Vec<String>,
    },
    /// `Match criteria…`.
    Match {
        /// Criteria words as written.
        criteria: Vec<String>,
    },
}

/// One block: a header and the directive and tag lines that follow it, across includes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Kind and patterns.
    pub kind: BlockKind,
    /// The `Host`/`Match` line (`None` for the global block).
    pub header: Option<LineRef>,
    /// Directive and tag-comment lines, in evaluation order.
    pub lines: Vec<LineRef>,
    /// For blocks inside a file included from within another block: that block, which must
    /// also apply.
    pub guard: Option<usize>,
}

/// Where to read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadOptions {
    /// Main config file (FR-001).
    pub root: PathBuf,
    /// SSH folder: relative `Include` paths resolve against it; its backup folder is skipped.
    pub ssh_dir: PathBuf,
    /// Home folder, for `~`.
    pub home: PathBuf,
}

/// The parsed configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigSet {
    /// Main config file.
    pub root: PathBuf,
    /// Files in include (= evaluation) order; the root first.
    pub sources: Vec<ConfigSource>,
    /// Blocks in evaluation order; index 0 is the global block.
    pub blocks: Vec<Block>,
    /// Folders whose content can change what an `Include` glob matches (watch these).
    pub include_dirs: Vec<PathBuf>,
    /// Files named by an `Include` without wildcards, whether or not they exist yet.
    pub include_files: Vec<PathBuf>,
    /// The root could not be read (other than "not found"): the reason.
    pub root_error: Option<String>,
}

struct Walk<'a> {
    opts: &'a LoadOptions,
    backups: Option<PathBuf>,
    set: ConfigSet,
}

fn canonical(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_owned())
}

impl ConfigSet {
    /// Reads the root and every include. A missing root gives an empty set.
    #[must_use]
    pub fn load(opts: &LoadOptions) -> Self {
        let mut w = Walk {
            opts,
            backups: std::fs::canonicalize(opts.ssh_dir.join(BACKUP_DIR_NAME)).ok(),
            set: ConfigSet {
                root: opts.root.clone(),
                sources: Vec::new(),
                blocks: vec![Block {
                    kind: BlockKind::Global,
                    header: None,
                    lines: Vec::new(),
                    guard: None,
                }],
                include_dirs: Vec::new(),
                include_files: Vec::new(),
                root_error: None,
            },
        };
        match ConfigSource::read(&opts.root) {
            Ok(src) => {
                let path = canonical(&opts.root);
                w.add_source(src, path, 0, &mut Vec::new(), 0);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => w.set.root_error = Some(e.to_string()),
        }
        w.set
    }

    /// The line a reference points to.
    #[must_use]
    pub fn line(&self, r: LineRef) -> &Line {
        &self.sources[r.source].lines[r.line]
    }

    /// Every problem, file by file in include order.
    pub fn problems(&self) -> impl Iterator<Item = &ParseProblem> {
        self.sources.iter().flat_map(|s| s.problems.iter())
    }

    /// Files whose change can change the hosts (FR-005): the root, every file read, and
    /// every non-wildcard `Include` target, existing or not.
    #[must_use]
    pub fn watch_files(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::iter::once(self.root.clone())
            .chain(self.sources.iter().map(|s| s.path.clone()))
            .chain(self.include_files.iter().cloned())
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// Files and folders to watch for changes: [`Self::watch_files`] plus
    /// [`Self::include_dirs`].
    #[must_use]
    pub fn watch_paths(&self) -> Vec<PathBuf> {
        let mut v = self.watch_files();
        v.extend(self.include_dirs.iter().cloned());
        v.sort();
        v.dedup();
        v
    }
}

impl Walk<'_> {
    /// Adds a source and walks its lines, appending to block `current` until a `Host` or
    /// `Match` line starts a new one.
    fn add_source(
        &mut self,
        mut src: ConfigSource,
        path: PathBuf,
        depth: usize,
        stack: &mut Vec<PathBuf>,
        current: usize,
    ) {
        src.path.clone_from(&path);
        for p in &mut src.problems {
            p.path.clone_from(&path);
        }
        let idx = self.set.sources.len();
        self.set.sources.push(src);
        stack.push(path);
        // Blocks in a file included from inside a Host/Match block also need that block.
        let guard = (depth > 0 && current != 0).then_some(current);
        let mut block = current;
        for line in 0..self.set.sources[idx].lines.len() {
            let r = LineRef { source: idx, line };
            match self.set.sources[idx].lines[line].kind.clone() {
                LineKind::Directive(d) if d.key == "host" || d.key == "match" => {
                    let kind = if d.key == "host" {
                        BlockKind::Host {
                            patterns: d.args.clone(),
                        }
                    } else {
                        BlockKind::Match {
                            criteria: d.args.clone(),
                        }
                    };
                    self.set.blocks.push(Block {
                        kind,
                        header: Some(r),
                        lines: Vec::new(),
                        guard,
                    });
                    block = self.set.blocks.len() - 1;
                }
                LineKind::Directive(d) if d.key == "include" => {
                    for pattern in &d.args {
                        self.include(pattern, r, depth, stack, block);
                    }
                }
                LineKind::Directive(_) => self.set.blocks[block].lines.push(r),
                LineKind::TagComment(_) => {
                    if matches!(self.set.blocks[block].kind, BlockKind::Host { .. }) {
                        self.set.blocks[block].lines.push(r);
                    } else {
                        let path = self.set.sources[idx].path.clone();
                        self.set.sources[idx].problems.push(ParseProblem::warning(
                            &path,
                            line + 1,
                            "problem-tag-outside-host",
                        ));
                    }
                }
                LineKind::Blank | LineKind::Comment | LineKind::Unparseable => {}
            }
        }
        stack.pop();
    }

    fn problem(&mut self, at: LineRef, id: &'static str, arg: &str) {
        let path = self.set.sources[at.source].path.clone();
        self.set.sources[at.source]
            .problems
            .push(ParseProblem::warning(&path, at.line + 1, id).arg("file", arg));
    }

    fn include(
        &mut self,
        pattern: &str,
        at: LineRef,
        depth: usize,
        stack: &mut Vec<PathBuf>,
        block: usize,
    ) {
        let expanded = expand_path(pattern, &self.opts.home, &self.opts.ssh_dir);
        match glob_dir(&expanded) {
            Some(dir) => self.set.include_dirs.push(dir),
            None => self.set.include_files.push(expanded.clone()),
        }
        let files: Vec<PathBuf> = glob(&expanded)
            .into_iter()
            .filter(|p| p.is_file())
            .filter(|p| {
                self.backups
                    .as_ref()
                    .is_none_or(|b| !canonical(p).starts_with(b))
            })
            .collect();
        if files.is_empty() {
            self.problem(at, "problem-include-missing", pattern);
            return;
        }
        for file in files {
            let path = canonical(&file);
            if stack.contains(&path) {
                self.problem(at, "problem-include-cycle", &file.display().to_string());
            } else if depth + 1 > MAX_INCLUDE_DEPTH {
                self.problem(at, "problem-include-depth", &file.display().to_string());
            } else {
                match ConfigSource::read(&file) {
                    Ok(src) => self.add_source(src, path, depth + 1, stack, block),
                    Err(_) => self.problem(
                        at,
                        "problem-include-unreadable",
                        &file.display().to_string(),
                    ),
                }
            }
        }
    }
}

/// `~` and `~/` expand to `home`; relative paths resolve against `ssh_dir`.
#[must_use]
pub fn expand_path(pattern: &str, home: &Path, ssh_dir: &Path) -> PathBuf {
    if pattern == "~" {
        return home.to_owned();
    }
    if let Some(rest) = pattern
        .strip_prefix("~/")
        .or_else(|| pattern.strip_prefix("~\\"))
    {
        return home.join(rest);
    }
    let p = Path::new(pattern);
    if p.is_absolute() {
        p.to_owned()
    } else {
        ssh_dir.join(p)
    }
}

fn has_wildcard(s: &str) -> bool {
    s.contains(['*', '?'])
}

/// The deepest folder of a glob pattern without wildcards, when the pattern has any.
fn glob_dir(pattern: &Path) -> Option<PathBuf> {
    let mut dir = PathBuf::new();
    for c in pattern.components() {
        // Only normal components hold wildcards: Windows' `\\?\` prefix is not one.
        if matches!(c, Component::Normal(_)) && has_wildcard(&c.as_os_str().to_string_lossy()) {
            return Some(dir);
        }
        dir.push(c);
    }
    None
}

/// Expands `*` and `?` in every path component, like glob(3): results are sorted and a
/// wildcard does not match a leading `.`. A pattern without wildcards returns the path if it
/// exists.
#[must_use]
pub fn glob(pattern: &Path) -> Vec<PathBuf> {
    let mut current = vec![PathBuf::new()];
    for c in pattern.components() {
        let part = c.as_os_str().to_string_lossy().into_owned();
        if !matches!(c, Component::Normal(_)) || !has_wildcard(&part) {
            for p in &mut current {
                p.push(c);
            }
            continue;
        }
        let mut next = Vec::new();
        for base in &current {
            let Ok(entries) = std::fs::read_dir(base) else {
                continue;
            };
            let mut names: Vec<String> = entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.') || part.starts_with('.'))
                .filter(|n| wildcard_match_exact(&part, n))
                .collect();
            names.sort();
            next.extend(names.into_iter().map(|n| base.join(n)));
        }
        current = next;
    }
    current.retain(|p| p.exists());
    current
}
