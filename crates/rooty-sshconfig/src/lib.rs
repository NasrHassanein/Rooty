//! Lossless OpenSSH client-config parser and writer: reads `~/.ssh/config` and its includes
//! byte-for-byte, resolves effective settings, and edits `#rooty:tags` comment lines only
//! (FR-002, FR-004, FR-006, FR-013).
#![deny(missing_docs)]

pub mod include;
pub mod keywords;
pub mod lexer;
pub mod parser;
pub mod pattern;
pub mod resolve;
pub mod tag_ops;
pub mod tags;
pub mod write;

pub use include::{Block, BlockKind, ConfigSet, LineRef};
pub use parser::{ConfigSource, Directive, Line, LineEnding, LineKind, ParseProblem, Severity};
pub use resolve::{EffectiveSettings, HostKeyPolicy, Resolved, Resolver};
