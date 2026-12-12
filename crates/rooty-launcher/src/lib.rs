//! The Windows launcher's rules (FR-028a; research R13, R30). `Rooty.exe` stays in place;
//! each version lives in `app-<version>\`. `launcher.toml` names the current and the previous
//! version and counts starts. Running executables cannot be replaced on Windows, which is why
//! switching versions is done by a separate program.
#![deny(missing_docs)]

use std::io;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

/// File next to `Rooty.exe`.
pub const FILE_NAME: &str = "launcher.toml";
/// Failed starts in a row after which the previous version is restored.
pub const MAX_FAILED_STARTS: u8 = 2;
/// Environment variable that tells the app where `launcher.toml` is, so it can report a
/// successful start.
pub const FILE_ENV: &str = "ROOTY_LAUNCHER_FILE";

/// What `launcher.toml` holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    /// The version to start.
    pub current: String,
    /// The version before the last update, kept until the new one has started well.
    pub previous: Option<String>,
    /// Starts since the last success.
    pub failed_starts: u8,
    /// Versions that failed twice and must not be installed again.
    pub skipped: Vec<String>,
}

/// What to do now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Start this version.
    Run(String),
    /// The current version failed twice: this one is current again.
    RolledBack {
        /// The version now current.
        restored: String,
        /// The version given up on.
        skipped: String,
    },
}

impl Layout {
    /// Reads the file's text; anything unreadable gives an empty layout.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let Ok(t) = text.parse::<Table>() else {
            return Self::default();
        };
        let string = |k: &str| t.get(k).and_then(Value::as_str).map(str::to_owned);
        Self {
            current: string("current").unwrap_or_default(),
            previous: string("previous").filter(|p| !p.is_empty()),
            failed_starts: t
                .get("failed_starts")
                .and_then(Value::as_integer)
                .and_then(|n| u8::try_from(n).ok())
                .map_or(0, |n| n.min(MAX_FAILED_STARTS)),
            skipped: t
                .get("skipped")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        }
    }

    /// The text to save.
    #[must_use]
    pub fn render(&self) -> String {
        let mut t = Table::new();
        t.insert("current".into(), self.current.clone().into());
        if let Some(p) = &self.previous {
            t.insert("previous".into(), p.clone().into());
        }
        t.insert("failed_starts".into(), i64::from(self.failed_starts).into());
        t.insert(
            "skipped".into(),
            Value::Array(self.skipped.iter().cloned().map(Value::String).collect()),
        );
        t.to_string()
    }

    /// Decides the next start and counts it. Only the first starts of a newly installed
    /// version count: without a `previous` there is nothing to go back to.
    pub fn begin_start(&mut self) -> Action {
        let Some(previous) = self.previous.clone() else {
            self.failed_starts = 0;
            return Action::Run(self.current.clone());
        };
        if self.failed_starts >= MAX_FAILED_STARTS {
            let skipped = std::mem::replace(&mut self.current, previous.clone());
            if !self.skipped.contains(&skipped) {
                self.skipped.push(skipped.clone());
            }
            self.previous = None;
            self.failed_starts = 0;
            return Action::RolledBack {
                restored: previous,
                skipped,
            };
        }
        self.failed_starts += 1;
        Action::Run(self.current.clone())
    }

    /// The app reported a successful start: the old version can go.
    pub fn succeeded(&mut self) -> Option<String> {
        self.failed_starts = 0;
        self.previous.take()
    }

    /// A user quit during start-up is not a failure.
    pub fn user_quit(&mut self) {
        self.failed_starts = self.failed_starts.saturating_sub(1);
    }

    /// Makes a freshly unpacked version current, keeping the one that was.
    pub fn switch_to(&mut self, version: &str) {
        if self.current != version {
            self.previous = Some(std::mem::replace(&mut self.current, version.to_owned()));
        }
        self.failed_starts = 0;
    }
}

/// The folder of a version inside the install folder.
#[must_use]
pub fn app_folder(root: &Path, version: &str) -> PathBuf {
    root.join(format!("app-{version}"))
}

/// The program to start for a version.
#[must_use]
pub fn app_exe(root: &Path, version: &str) -> PathBuf {
    app_folder(root, version).join("rooty-app.exe")
}

/// Reads `launcher.toml` in `root`.
///
/// # Errors
///
/// The file does not exist or cannot be read.
pub fn load(root: &Path) -> io::Result<Layout> {
    Ok(Layout::parse(&std::fs::read_to_string(
        root.join(FILE_NAME),
    )?))
}

/// Writes `launcher.toml` in `root`, by writing a temporary file and renaming it.
///
/// # Errors
///
/// The file could not be written.
pub fn save(root: &Path, layout: &Layout) -> io::Result<()> {
    let tmp = root.join(format!("{FILE_NAME}.tmp"));
    std::fs::write(&tmp, layout.render())?;
    std::fs::rename(tmp, root.join(FILE_NAME))
}

/// One launch: counts the start (saved before the app runs), picks the version and, after a
/// rollback, deletes the folder of the version given up on.
///
/// # Errors
///
/// The layout is missing or cannot be saved, or the chosen version's folder is gone.
pub fn prepare(root: &Path) -> io::Result<(Action, PathBuf)> {
    let mut layout = load(root)?;
    if layout.current.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "no current version",
        ));
    }
    let action = layout.begin_start();
    save(root, &layout)?;
    if let Action::RolledBack { skipped, .. } = &action {
        let _ = std::fs::remove_dir_all(app_folder(root, skipped));
    }
    let version = match &action {
        Action::Run(v) => v,
        Action::RolledBack { restored, .. } => restored,
    };
    let exe = app_exe(root, version);
    if exe.is_file() {
        Ok((action, exe))
    } else {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            exe.display().to_string(),
        ))
    }
}

/// Records a successful start in `launcher.toml` (called by the app) and deletes the old
/// version's folder.
///
/// # Errors
///
/// The file could not be read or written.
pub fn mark_success(root: &Path) -> io::Result<()> {
    let mut layout = load(root)?;
    if layout.failed_starts == 0 && layout.previous.is_none() {
        return Ok(());
    }
    if let Some(old) = layout.succeeded() {
        let _ = std::fs::remove_dir_all(app_folder(root, &old));
    }
    save(root, &layout)
}
