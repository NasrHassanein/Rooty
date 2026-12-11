//! Atomic write-then-rename and symbolic-link resolution (FR-007, FR-007b; research R3).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{FsError, Result};

/// Longest chain of symbolic links followed before giving up, as on Linux.
pub const MAX_LINK_DEPTH: usize = 40;

/// Follows `path` through every symbolic link to the real file and returns its path.
///
/// Relative link targets are resolved against the folder holding the link. The links
/// themselves are never changed. A path that does not exist is returned as is, so new files
/// can be created.
///
/// # Errors
/// [`FsError::LinkLoop`] for chains longer than [`MAX_LINK_DEPTH`] (including loops), or
/// [`FsError::Io`] if a link cannot be read.
pub fn resolve_link_chain(path: &Path) -> Result<PathBuf> {
    let mut current = path.to_path_buf();
    for _ in 0..=MAX_LINK_DEPTH {
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let target = fs::read_link(&current).map_err(FsError::io("read link", &current))?;
                current = match current.parent() {
                    Some(parent) if target.is_relative() => parent.join(target),
                    _ => target,
                };
            }
            Ok(_) => return Ok(current),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(current),
            Err(e) => return Err(FsError::io("read metadata of", &current)(e)),
        }
    }
    Err(FsError::LinkLoop(path.to_path_buf()))
}

/// Replaces the file at `path` with `contents` so that readers see either the old or the new
/// content, never a mix.
///
/// The new content goes to a temporary file in the same folder, is flushed to disk, gets the
/// old file's permissions, and is then renamed over `path`. `path` must already be the real
/// file (see [`resolve_link_chain`]); a link at `path` would be replaced. If any step fails,
/// the temporary file is removed and the old file is untouched.
///
/// # Errors
/// [`FsError::Io`] naming the step that failed.
pub fn write_atomic(path: &Path, contents: &[u8]) -> Result<()> {
    let dir = parent_dir(path);
    let old_permissions = match fs::metadata(path) {
        Ok(meta) => Some(meta.permissions()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(FsError::io("read metadata of", path)(e)),
    };
    let (tmp_path, mut tmp) = create_temp(&dir, path)?;
    let result = (|| {
        tmp.write_all(contents)
            .map_err(FsError::io("write", &tmp_path))?;
        if let Some(permissions) = old_permissions {
            fs::set_permissions(&tmp_path, permissions)
                .map_err(FsError::io("set permissions of", &tmp_path))?;
        }
        tmp.sync_all().map_err(FsError::io("flush", &tmp_path))?;
        drop(tmp);
        fs::rename(&tmp_path, path).map_err(FsError::io("rename", path))
    })();
    if result.is_err() {
        // Best effort: the error being returned is the useful one.
        let _ = fs::remove_file(&tmp_path);
        return result;
    }
    sync_dir(&dir)
}

fn parent_dir(path: &Path) -> PathBuf {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

fn create_temp(dir: &Path, target: &Path) -> Result<(PathBuf, File)> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let name = target
        .file_name()
        .map_or_else(|| "file".into(), |n| n.to_string_lossy());
    loop {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let tmp = dir.join(format!(".{name}.rooty-tmp-{}-{n}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(FsError::io("create temporary file in", dir)(e)),
        }
    }
}

/// Flushes the folder entry so the rename survives a crash (Unix only; NTFS journals it).
#[cfg(unix)]
fn sync_dir(dir: &Path) -> Result<()> {
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(FsError::io("flush folder", dir))
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn sync_dir(_dir: &Path) -> Result<()> {
    Ok(())
}
