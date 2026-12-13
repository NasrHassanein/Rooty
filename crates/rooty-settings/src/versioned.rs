//! Versioned TOML files owned by Rooty (FR-035; research R31; contracts/settings-schema.md
//! §Versioning).
//!
//! Every file has a top-level `schema_version`. On load:
//!
//! | File | Result |
//! |------|--------|
//! | missing | defaults ([`LoadOutcome::Missing`]) |
//! | not TOML, or `schema_version` not a positive integer | renamed to `<name>.corrupt-<time>`, defaults |
//! | older version | copied to `<name>.pre-v<old>`, upgraded in memory, saved |
//! | newer version | read as is and never written; this version saves to `<stem>.v<n>.toml` |
//!
//! Saves are atomic ([`rooty_fsutil::write_atomic`]). A failed save leaves the old file
//! untouched; [`Store`] keeps the in-memory table and stays dirty until a save succeeds.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use rooty_fsutil::FsError;
use toml::{Table, Value};

/// Name of the version key at the top of every file.
pub const VERSION_KEY: &str = "schema_version";

/// A save that failed; the file on disk is unchanged.
#[derive(Debug, thiserror::Error)]
#[error("could not save {path}: {source}")]
pub struct SaveError {
    /// The file Rooty tried to write.
    pub path: PathBuf,
    /// Why it failed.
    #[source]
    pub source: FsError,
}

/// What [`VersionedFile::load`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// No file yet; defaults are used.
    Missing,
    /// The file has the supported version.
    Current,
    /// An older file was upgraded; the original was kept at `kept`.
    Upgraded {
        /// The old version.
        from: u32,
        /// The copy of the old file, or `None` if it could not be made; saves then fail.
        kept: Option<PathBuf>,
    },
    /// A newer Rooty wrote the file. It is read but not written; saves go to
    /// [`VersionedFile::write_path`].
    Newer {
        /// The version in the file.
        found: u32,
    },
    /// The file was unreadable or invalid. It was renamed to `kept` (if the rename worked)
    /// and defaults are used. The app shows a warning notice (FR-034).
    Corrupt {
        /// Where the bad file now is, or `None` if it could not be renamed.
        kept: Option<PathBuf>,
        /// Why the file was rejected.
        reason: String,
    },
}

/// One Rooty-owned TOML file and the schema version this build supports.
#[derive(Debug, Clone)]
pub struct VersionedFile {
    path: PathBuf,
    supported: u32,
    /// True after loading a newer file: never write `path`.
    newer_on_disk: bool,
    /// Why saves are refused, if they are.
    blocked: Option<String>,
}

/// Largest settings file that is read; real ones are a few kilobytes.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

impl VersionedFile {
    /// A file at `path` whose current schema is `supported` (at least 1).
    #[must_use]
    pub fn new(path: impl Into<PathBuf>, supported: u32) -> Self {
        Self {
            path: path.into(),
            supported: supported.max(1),
            newer_on_disk: false,
            blocked: None,
        }
    }

    /// The main file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The schema version this build writes.
    #[must_use]
    pub fn supported(&self) -> u32 {
        self.supported
    }

    /// Where saves go: the main file, or `<stem>.v<supported>.toml` beside it while a newer
    /// file is on disk.
    #[must_use]
    pub fn write_path(&self) -> PathBuf {
        if self.newer_on_disk {
            self.own_version_path()
        } else {
            self.path.clone()
        }
    }

    fn own_version_path(&self) -> PathBuf {
        let stem = self
            .path
            .file_stem()
            .map_or_else(|| "file".into(), |s| s.to_string_lossy());
        self.path
            .with_file_name(format!("{stem}.v{}.toml", self.supported))
    }

    fn sibling(&self, suffix: &str) -> PathBuf {
        let name = self
            .path
            .file_name()
            .map_or_else(|| "file".into(), |s| s.to_string_lossy());
        self.path.with_file_name(format!("{name}.{suffix}"))
    }

    /// Reads the file and applies the rules in the module docs. `upgrade(old, table)` brings
    /// an older table up to the supported version in place; it runs once per load, with the
    /// file's version.
    ///
    /// The returned table never contains `schema_version`.
    pub fn load(
        &mut self,
        now: SystemTime,
        upgrade: impl FnOnce(u32, &mut Table),
    ) -> (Table, LoadOutcome) {
        self.newer_on_disk = false;
        self.blocked = None;
        // Settings files are untrusted input (CHK019): a huge one is set aside, not read.
        if fs::metadata(&self.path).is_ok_and(|m| m.len() > MAX_FILE_BYTES) {
            return self.corrupt(now, format!("is larger than {MAX_FILE_BYTES} bytes"));
        }
        let text = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return (Table::new(), LoadOutcome::Missing);
            }
            Err(e) => return self.corrupt(now, format!("cannot be read: {e}")),
        };
        let (mut table, version) = match parse(&text) {
            Ok(parsed) => parsed,
            Err(reason) => return self.corrupt(now, reason),
        };
        if version == self.supported {
            return (table, LoadOutcome::Current);
        }
        if version > self.supported {
            self.newer_on_disk = true;
            // Our own earlier saves, if any, take precedence over the newer file.
            if let Ok(own) = fs::read(self.own_version_path())
                && let Ok((own_table, v)) = parse(&own)
                && v == self.supported
            {
                table = own_table;
            }
            return (table, LoadOutcome::Newer { found: version });
        }
        let kept = self.sibling(&format!("pre-v{version}"));
        upgrade(version, &mut table);
        let kept = match fs::copy(&self.path, &kept) {
            Ok(_) => {
                // Best effort: if this save fails, the owner's next save retries (FR-035).
                let _ = self.save(&table);
                Some(kept)
            }
            Err(e) => {
                // Never overwrite an old file without keeping a copy: saves fail and the
                // "Could not save a Rooty file" notice explains why.
                self.blocked = Some(format!("could not keep a copy of the older file: {e}"));
                None
            }
        };
        (
            table,
            LoadOutcome::Upgraded {
                from: version,
                kept,
            },
        )
    }

    fn corrupt(&self, now: SystemTime, reason: String) -> (Table, LoadOutcome) {
        let stamp = rooty_fsutil::time::rfc3339(now).replace(':', "-");
        let kept = self.sibling(&format!("corrupt-{stamp}"));
        let kept = fs::rename(&self.path, &kept).ok().map(|()| kept);
        (Table::new(), LoadOutcome::Corrupt { kept, reason })
    }

    /// Writes `table` with `schema_version` set to the supported version, atomically, to
    /// [`Self::write_path`]. Creates the folder if needed.
    ///
    /// # Errors
    /// [`SaveError`] naming the file; the old file is unchanged.
    pub fn save(&self, table: &Table) -> Result<(), SaveError> {
        let path = self.write_path();
        let err = |source| SaveError {
            path: path.clone(),
            source,
        };
        if let Some(reason) = &self.blocked {
            let source = std::io::Error::other(reason.clone());
            return Err(err(FsError::Io {
                op: "write",
                path: path.clone(),
                source,
            }));
        }
        let mut doc = Table::new();
        doc.insert(
            VERSION_KEY.into(),
            Value::Integer(i64::from(self.supported)),
        );
        doc.extend(
            table
                .iter()
                .filter(|(k, _)| *k != VERSION_KEY)
                .map(|(k, v)| (k.clone(), v.clone())),
        );
        let text = toml::to_string(&doc).map_err(|e| {
            err(FsError::Io {
                op: "serialize",
                path: path.clone(),
                source: std::io::Error::other(e),
            })
        })?;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|source| {
                err(FsError::Io {
                    op: "create",
                    path: dir.into(),
                    source,
                })
            })?;
        }
        rooty_fsutil::write_atomic(&path, text.as_bytes()).map_err(err)
    }
}

/// Parses TOML and removes a valid `schema_version`. A file without one is version 1.
fn parse(bytes: &[u8]) -> Result<(Table, u32), String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "is not UTF-8".to_owned())?;
    let mut table: Table = text
        .parse()
        .map_err(|e: toml::de::Error| e.message().to_owned())?;
    let version = match table.remove(VERSION_KEY) {
        None => 1,
        Some(Value::Integer(v)) => u32::try_from(v)
            .ok()
            .filter(|v| *v >= 1)
            .ok_or_else(|| format!("{VERSION_KEY} {v} is not a positive number"))?,
        Some(other) => return Err(format!("{VERSION_KEY} is a {}", other.type_str())),
    };
    Ok((table, version))
}

/// A loaded file plus its in-memory table and an unsaved-changes flag (research R31).
#[derive(Debug)]
pub struct Store {
    file: VersionedFile,
    table: Table,
    dirty: bool,
}

impl Store {
    /// Loads `file` (see [`VersionedFile::load`]).
    pub fn open(
        mut file: VersionedFile,
        now: SystemTime,
        upgrade: impl FnOnce(u32, &mut Table),
    ) -> (Self, LoadOutcome) {
        let (table, outcome) = file.load(now, upgrade);
        (
            Self {
                file,
                table,
                dirty: false,
            },
            outcome,
        )
    }

    /// The current table.
    #[must_use]
    pub fn table(&self) -> &Table {
        &self.table
    }

    /// The file behind this store.
    #[must_use]
    pub fn file(&self) -> &VersionedFile {
        &self.file
    }

    /// Changes the table and marks it unsaved.
    pub fn update(&mut self, change: impl FnOnce(&mut Table)) {
        change(&mut self.table);
        self.dirty = true;
    }

    /// Whether there are unsaved changes.
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Saves if dirty. On failure the table is kept and the store stays dirty.
    ///
    /// # Errors
    /// [`SaveError`] from [`VersionedFile::save`].
    pub fn flush(&mut self) -> Result<(), SaveError> {
        if self.dirty {
            self.file.save(&self.table)?;
            self.dirty = false;
        }
        Ok(())
    }
}
