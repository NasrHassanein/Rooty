//! Backups of user SSH files in `~/.ssh/.rooty-backups/` (FR-007a; research R3).
//!
//! A backup is named `<file name>.<path id>.<UTC time>`, for example
//! `config.1a2b3c4d.20261211T101500.123Z`. The path id is the first 4 bytes of the SHA-256 of
//! the original's full path, so two files called `config` in different folders keep separate
//! histories. Names sort in time order, and only the newest [`KEEP_PER_FILE`] are kept.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{FsError, Result, hash_bytes};

/// Name of the backup folder inside the user's SSH folder. The leading dot keeps it out of
/// `Include ~/.ssh/*` globs.
pub const BACKUP_DIR_NAME: &str = ".rooty-backups";

/// Backups kept per original file (FR-007a).
pub const KEEP_PER_FILE: usize = 10;

/// The backup folder for one SSH folder.
#[derive(Debug, Clone)]
pub struct BackupStore {
    dir: PathBuf,
}

impl BackupStore {
    /// The store inside `ssh_dir` (normally `~/.ssh`). Nothing is created until the first
    /// backup.
    #[must_use]
    pub fn new(ssh_dir: &Path) -> Self {
        Self {
            dir: ssh_dir.join(BACKUP_DIR_NAME),
        }
    }

    /// The backup folder, shown in settings (FR-007a).
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Whether `path` is inside the backup folder; such files are never read as SSH config.
    #[must_use]
    pub fn contains(&self, path: &Path) -> bool {
        path.starts_with(&self.dir)
    }

    /// Copies `original` into the store, keeping its permissions, then deletes all but the
    /// newest [`KEEP_PER_FILE`] backups of that file. Creates the folder, readable only by the
    /// user, if needed. Returns the backup's path.
    ///
    /// # Errors
    /// [`FsError::Io`] if the folder cannot be created or secured, or the copy fails.
    pub fn create(&self, original: &Path, now: SystemTime) -> Result<PathBuf> {
        self.ensure_dir()?;
        let prefix = file_prefix(original);
        let mut time = now;
        let backup = loop {
            let candidate = self.dir.join(format!("{prefix}{}", utc_stamp(time)));
            if !candidate.exists() {
                break candidate;
            }
            time += Duration::from_millis(1);
        };
        fs::copy(original, &backup).map_err(FsError::io("back up", original))?;
        self.prune(&prefix)?;
        Ok(backup)
    }

    /// Backups of `original`, newest first.
    ///
    /// # Errors
    /// [`FsError::Io`] if the folder exists but cannot be listed.
    pub fn list(&self, original: &Path) -> Result<Vec<PathBuf>> {
        let mut found = self.matching(&file_prefix(original))?;
        found.reverse();
        Ok(found)
    }

    /// Backups whose name starts with `prefix`, oldest first.
    fn matching(&self, prefix: &str) -> Result<Vec<PathBuf>> {
        let entries = match fs::read_dir(&self.dir) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(FsError::io("list", &self.dir)(e)),
        };
        let mut names: Vec<String> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(FsError::io("list", &self.dir))?;
            if let Some(name) = entry.file_name().to_str()
                && name.starts_with(prefix)
            {
                names.push(name.to_owned());
            }
        }
        names.sort();
        Ok(names.into_iter().map(|n| self.dir.join(n)).collect())
    }

    fn prune(&self, prefix: &str) -> Result<()> {
        let all = self.matching(prefix)?;
        let excess = all.len().saturating_sub(KEEP_PER_FILE);
        for old in &all[..excess] {
            fs::remove_file(old).map_err(FsError::io("delete old backup", old))?;
        }
        Ok(())
    }

    fn ensure_dir(&self) -> Result<()> {
        if !self.dir.is_dir() {
            fs::create_dir_all(&self.dir).map_err(FsError::io("create", &self.dir))?;
        }
        restrict_to_user(&self.dir)
    }
}

/// `<file name>.<path id>.` for `original`.
fn file_prefix(original: &Path) -> String {
    let name = original
        .file_name()
        .map_or_else(|| "file".into(), |n| n.to_string_lossy());
    let id = hash_bytes(original.as_os_str().as_encoded_bytes()).short_hex(4);
    format!("{name}.{id}.")
}

/// Mode 0700 on Unix.
#[cfg(unix)]
fn restrict_to_user(dir: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .map_err(FsError::io("set permissions of", dir))
}

/// Removes inherited entries and grants full control to the current user only.
#[cfg(windows)]
fn restrict_to_user(dir: &Path) -> Result<()> {
    let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
        (Ok(domain), Ok(name)) => format!("{domain}\\{name}"),
        (_, Ok(name)) => name,
        _ => {
            return Err(FsError::io("find user name to secure", dir)(
                std::io::Error::other("USERNAME is not set"),
            ));
        }
    };
    let status = std::process::Command::new("icacls")
        .arg(dir)
        .args([
            "/inheritance:r",
            "/grant:r",
            &format!("{user}:(OI)(CI)F"),
            "/q",
        ])
        .stdout(std::process::Stdio::null())
        .status()
        .map_err(FsError::io("run icacls on", dir))?;
    if status.success() {
        Ok(())
    } else {
        Err(FsError::io("secure", dir)(std::io::Error::other(format!(
            "icacls failed: {status}"
        ))))
    }
}

/// `YYYYMMDDTHHMMSS.mmmZ` in UTC. Times before 1970 are written as 1970.
#[must_use]
pub fn utc_stamp(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since.as_secs();
    let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX / 2);
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        since.subsec_millis()
    )
}

/// Days since 1970-01-01 to (year, month, day), from Howard Hinnant's `civil_from_days`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    // d is 1..=31 and m is 1..=12, so the conversions cannot fail.
    (
        y,
        u32::try_from(m).unwrap_or(1),
        u32::try_from(d).unwrap_or(1),
    )
}
