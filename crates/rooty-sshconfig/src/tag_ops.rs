//! Renaming or deleting a tag everywhere (FR-013b, FR-034; contracts/tag-comment.md
//! "Multi-file operations").
//!
//! Every affected file is checked first; if any is changed or read-only nothing is written.
//! Files are then written one by one. If a write fails, each file already written is put
//! back from its backup, but only if it still holds exactly what Rooty wrote; any other is
//! left alone and reported with its backup so the user can review it.

use std::path::PathBuf;
use std::time::SystemTime;

use rooty_fsutil::{BackupStore, ContentHash, FsError, hash_file, write_atomic};

use crate::parser::ConfigSource;
use crate::tags::{TagNameError, validate_tag};
use crate::write::{check_writable, write_source};

/// What to do with a tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagOp {
    /// Rename `from` (any case) to `to` on every host.
    Rename {
        /// Current name.
        from: String,
        /// New name.
        to: String,
    },
    /// Remove the tag from every host.
    Delete {
        /// The tag (any case).
        name: String,
    },
}

/// One file to write.
#[derive(Debug, Clone)]
pub struct PlannedWrite {
    /// The file, as read.
    pub path: PathBuf,
    /// Its content hash when read.
    pub expected: ContentHash,
    /// The new content.
    pub new: ConfigSource,
}

/// A file Rooty wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    /// The file as named in the plan.
    pub path: PathBuf,
    /// The real file written (links followed).
    pub target: PathBuf,
    /// Backup of the previous content.
    pub backup: PathBuf,
    /// Hash of what Rooty wrote.
    pub written_hash: ContentHash,
}

/// A file that was not restored after a failure because something else changed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedsReview {
    /// The file.
    pub path: PathBuf,
    /// Its backup from before the operation.
    pub backup: PathBuf,
}

/// Why the operation did not complete.
#[derive(Debug)]
pub enum TagOpError {
    /// Files that are changed on disk or read-only; nothing was written.
    Blocked(Vec<(PathBuf, FsError)>),
    /// Writing `path` failed after other files were written.
    Failed {
        /// The file that could not be written.
        path: PathBuf,
        /// Why (boxed to keep the error type small).
        error: Box<FsError>,
        /// Files put back from their backups.
        restored: Vec<PathBuf>,
        /// Files left as they are, for the "Files need review" notice.
        needs_review: Vec<NeedsReview>,
    },
}

/// The files `op` changes, with their new content. Files not valid UTF-8 are skipped.
///
/// # Errors
/// The new name of a rename is not a valid tag name.
pub fn plan(sources: &[ConfigSource], op: &TagOp) -> Result<Vec<PlannedWrite>, TagNameError> {
    let (from, to) = match op {
        TagOp::Rename { from, to } => (from.as_str(), Some(validate_tag(to)?)),
        TagOp::Delete { name } => (name.as_str(), None),
    };
    Ok(sources
        .iter()
        .filter_map(|s| {
            s.with_tag_renamed(from, to.as_deref())
                .map(|new| PlannedWrite {
                    path: s.path.clone(),
                    expected: s.content_hash,
                    new,
                })
        })
        .collect())
}

/// Checks every planned file.
///
/// # Errors
/// [`TagOpError::Blocked`] naming every file that is changed or read-only.
pub fn precheck(plan: &[PlannedWrite]) -> Result<(), TagOpError> {
    let blocked: Vec<(PathBuf, FsError)> = plan
        .iter()
        .filter_map(|w| {
            check_writable(&w.path, &w.expected)
                .err()
                .map(|e| (w.path.clone(), e))
        })
        .collect();
    if blocked.is_empty() {
        Ok(())
    } else {
        Err(TagOpError::Blocked(blocked))
    }
}

/// Checks, then writes every planned file.
///
/// # Errors
/// See [`precheck`] and [`write_all`].
pub fn apply(
    plan: &[PlannedWrite],
    backups: &BackupStore,
    now: SystemTime,
) -> Result<Vec<Written>, TagOpError> {
    precheck(plan)?;
    write_all(plan, backups, now, &mut |_| {})
}

/// Writes the planned files in order, calling `before_each(i)` before file `i` (tests use
/// it to change files mid-operation). On a failure, rolls back as described in the module
/// documentation.
///
/// # Errors
/// [`TagOpError::Failed`].
pub fn write_all(
    plan: &[PlannedWrite],
    backups: &BackupStore,
    now: SystemTime,
    before_each: &mut dyn FnMut(usize),
) -> Result<Vec<Written>, TagOpError> {
    let mut done: Vec<Written> = Vec::new();
    for (i, w) in plan.iter().enumerate() {
        before_each(i);
        match write_source(&w.new, &w.expected, backups, now) {
            Ok(o) => done.push(Written {
                path: w.path.clone(),
                target: o.target,
                backup: o.backup,
                written_hash: o.new_hash,
            }),
            Err(error) => {
                let (restored, needs_review) = roll_back(&done);
                return Err(TagOpError::Failed {
                    path: w.path.clone(),
                    error: Box::new(error),
                    restored,
                    needs_review,
                });
            }
        }
    }
    Ok(done)
}

fn roll_back(done: &[Written]) -> (Vec<PathBuf>, Vec<NeedsReview>) {
    let mut restored = Vec::new();
    let mut review = Vec::new();
    for w in done {
        let unchanged = hash_file(&w.target).is_ok_and(|h| h == w.written_hash);
        let put_back = unchanged
            && std::fs::read(&w.backup).is_ok_and(|b| write_atomic(&w.target, &b).is_ok());
        if put_back {
            restored.push(w.path.clone());
        } else {
            review.push(NeedsReview {
                path: w.path.clone(),
                backup: w.backup.clone(),
            });
        }
    }
    (restored, review)
}
