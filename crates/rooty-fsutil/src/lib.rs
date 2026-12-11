//! Safe file operations shared by all Rooty crates: atomic write-then-rename, symlink-chain
//! resolution, content hashing, and backups of user SSH files (FR-007, FR-007a, FR-007b).
//!
//! The usual entry point is [`write_with_backup`], which applies every rule for writing a
//! user SSH file: resolve links, check for conflicts and read-only files, back up, then write
//! atomically.
#![deny(missing_docs)]

pub mod atomic;
pub mod backup;
pub mod hash;
pub mod time;

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub use atomic::{resolve_link_chain, write_atomic};
pub use backup::{BACKUP_DIR_NAME, BackupStore, KEEP_PER_FILE};
pub use hash::{ContentHash, hash_bytes, hash_file};

/// Errors from Rooty's file operations. Every variant names the path involved.
#[derive(Debug, thiserror::Error)]
pub enum FsError {
    /// An operating-system call failed.
    #[error("{op} {path}: {source}")]
    Io {
        /// What Rooty was doing, for example "rename".
        op: &'static str,
        /// The file or folder involved.
        path: PathBuf,
        /// The underlying error.
        #[source]
        source: io::Error,
    },
    /// The file changed on disk since Rooty last read it (FR-013a).
    #[error("{0} was changed by another program")]
    Conflict(PathBuf),
    /// The file is read-only, so Rooty will not write it (FR-013a).
    #[error("{0} is read-only")]
    ReadOnly(PathBuf),
    /// A chain of symbolic links is longer than [`atomic::MAX_LINK_DEPTH`] or loops.
    #[error("too many symbolic links starting at {0}")]
    LinkLoop(PathBuf),
}

impl FsError {
    pub(crate) fn io<'a>(op: &'static str, path: &'a Path) -> impl FnOnce(io::Error) -> Self + 'a {
        move |source| Self::Io {
            op,
            path: path.to_path_buf(),
            source,
        }
    }
}

/// Result type for this crate.
pub type Result<T> = std::result::Result<T, FsError>;

/// What [`write_with_backup`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WriteOutcome {
    /// The real file that was written (after following links).
    pub target: PathBuf,
    /// The backup made before writing.
    pub backup: PathBuf,
    /// Hash of the new content, to remember for the next conflict check.
    pub new_hash: ContentHash,
}

/// Writes `contents` to the user file at `path` following FR-007/FR-007a/FR-007b.
///
/// Steps: follow symbolic links to the real file; if `expected` is given and the file's
/// current hash differs, return [`FsError::Conflict`]; if the file is read-only return
/// [`FsError::ReadOnly`]; copy the file into `backups`; then replace it atomically. Links are
/// left unchanged. On any error the original file is untouched.
///
/// # Errors
/// [`FsError::Conflict`], [`FsError::ReadOnly`], [`FsError::LinkLoop`], or [`FsError::Io`].
pub fn write_with_backup(
    path: &Path,
    contents: &[u8],
    expected: Option<&ContentHash>,
    backups: &BackupStore,
    now: SystemTime,
) -> Result<WriteOutcome> {
    let target = resolve_link_chain(path)?;
    if let Some(expected) = expected
        && hash_file(&target)? != *expected
    {
        return Err(FsError::Conflict(target));
    }
    let meta = std::fs::metadata(&target).map_err(FsError::io("read metadata of", &target))?;
    if meta.permissions().readonly() {
        return Err(FsError::ReadOnly(target));
    }
    let backup = backups.create(&target, now)?;
    write_atomic(&target, contents)?;
    Ok(WriteOutcome {
        target,
        backup,
        new_hash: hash_bytes(contents),
    })
}
