//! Safe tag write-back (research R3; FR-007, FR-007a, FR-007b, FR-013a; data-model.md
//! `ConfigSource.read_only`, `ConfigSource.content_hash`).
//!
//! A file is written only if it is unchanged since Rooty read it and not read-only. Links
//! are followed to the real file, which is backed up first and then replaced atomically.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rooty_fsutil::{
    BackupStore, ContentHash, FsError, WriteOutcome, hash_bytes, resolve_link_chain,
    write_with_backup,
};

use crate::parser::ConfigSource;
use crate::tags::TagEditError;

/// Why a tag change was not saved.
#[derive(Debug, thiserror::Error)]
pub enum TagWriteError {
    /// Changed on disk, read-only, or an I/O failure (FR-013a).
    #[error(transparent)]
    Fs(#[from] FsError),
    /// The change cannot be made to this file.
    #[error("cannot edit tags: {0:?}")]
    Edit(TagEditError),
}

/// Checks that the file at `path` (after following links) still has content `expected` and
/// is not read-only. Returns the real file.
///
/// # Errors
/// [`FsError::Conflict`], [`FsError::ReadOnly`], [`FsError::LinkLoop`] or [`FsError::Io`].
pub fn check_writable(path: &Path, expected: &ContentHash) -> Result<PathBuf, FsError> {
    let target = resolve_link_chain(path)?;
    let bytes = std::fs::read(&target).map_err(|source| FsError::Io {
        op: "read",
        path: target.clone(),
        source,
    })?;
    if hash_bytes(&bytes) != *expected {
        return Err(FsError::Conflict(target));
    }
    let meta = std::fs::metadata(&target).map_err(|source| FsError::Io {
        op: "read metadata of",
        path: target.clone(),
        source,
    })?;
    if meta.permissions().readonly() {
        return Err(FsError::ReadOnly(target));
    }
    Ok(target)
}

/// Writes `new` over its file, which must still have content `expected`.
///
/// # Errors
/// See [`write_with_backup`].
pub fn write_source(
    new: &ConfigSource,
    expected: &ContentHash,
    backups: &BackupStore,
    now: SystemTime,
) -> Result<WriteOutcome, FsError> {
    write_with_backup(&new.path, &new.to_bytes(), Some(expected), backups, now)
}

/// Sets the tags of the block whose `Host` line is the 0-based line `header` of the file at
/// `path`, which Rooty read with content hash `expected`.
///
/// # Errors
/// [`TagWriteError::Fs`] if the file changed, is read-only or cannot be written;
/// [`TagWriteError::Edit`] if the line is not a `Host` line or the file is not UTF-8.
pub fn set_host_tags(
    path: &Path,
    header: usize,
    tags: &[String],
    expected: &ContentHash,
    backups: &BackupStore,
    now: SystemTime,
) -> Result<WriteOutcome, TagWriteError> {
    let target = check_writable(path, expected)?;
    let current = ConfigSource::read(&target).map_err(|source| FsError::Io {
        op: "read",
        path: target.clone(),
        source,
    })?;
    if current.content_hash != *expected {
        return Err(FsError::Conflict(target).into());
    }
    let new = current
        .with_block_tags(header, tags)
        .map_err(TagWriteError::Edit)?;
    Ok(write_source(&new, expected, backups, now)?)
}
