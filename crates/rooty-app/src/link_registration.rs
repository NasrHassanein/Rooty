//! `rooty://` link handler for the `AppImage` (FR-033a; research R26). Packages and the Flatpak
//! register at install; the `AppImage` has no install step, so it registers only when the user
//! opts in: a desktop file pointing at the current `AppImage` path plus `xdg-mime default`.
//! Unregistering removes the file and restores the previous default handler, if recorded.

use std::io;
use std::path::{Path, PathBuf};

/// Desktop file name (also the app ID).
pub const DESKTOP_FILE: &str = "dev.rooty.Rooty.desktop";
/// MIME type of `rooty://` links.
pub const SCHEME_MIME: &str = "x-scheme-handler/rooty";
/// File in Rooty's state folder holding the handler that was default before Rooty.
pub const PREVIOUS_FILE: &str = "link-handler-previous";

/// Reads and sets the default handler (`xdg-mime` in the app; a fake in tests).
pub trait MimeDefaults {
    /// The current default desktop file for `mime`, if any.
    fn query(&self, mime: &str) -> Option<String>;
    /// Makes `desktop` the default for `mime`.
    ///
    /// # Errors
    /// The tool failed.
    fn set(&self, mime: &str, desktop: &str) -> io::Result<()>;
}

/// `xdg-mime` from `PATH`.
#[derive(Debug, Clone, Copy, Default)]
pub struct XdgMime;

impl MimeDefaults for XdgMime {
    fn query(&self, mime: &str) -> Option<String> {
        let out = std::process::Command::new("xdg-mime")
            .args(["query", "default", mime])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        (out.status.success() && !text.is_empty()).then_some(text)
    }

    fn set(&self, mime: &str, desktop: &str) -> io::Result<()> {
        let status = std::process::Command::new("xdg-mime")
            .args(["default", desktop, mime])
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("xdg-mime exited with {status}")))
        }
    }
}

/// Where registration writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Locations {
    /// The running `AppImage` (`$APPIMAGE`); `None` when not running as an `AppImage`.
    pub appimage: Option<PathBuf>,
    /// `$XDG_DATA_HOME` (usually `~/.local/share`).
    pub data_home: PathBuf,
    /// Rooty's state folder (holds [`PREVIOUS_FILE`]).
    pub state: PathBuf,
}

impl Locations {
    /// This process's locations: `$APPIMAGE`, `$XDG_DATA_HOME` (default `~/.local/share`).
    #[must_use]
    pub fn current(home: &Path, state: &Path) -> Self {
        let appimage = std::env::var_os("APPIMAGE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| home.join(".local").join("share"));
        Self {
            appimage,
            data_home,
            state: state.to_owned(),
        }
    }

    /// The desktop file path.
    #[must_use]
    pub fn desktop_file(&self) -> PathBuf {
        self.data_home.join("applications").join(DESKTOP_FILE)
    }

    fn previous_file(&self) -> PathBuf {
        self.state.join(PREVIOUS_FILE)
    }
}

/// Quotes a path for a desktop file `Exec` line (Desktop Entry spec: double quotes with
/// `"`, `` ` ``, `$` and `\` escaped).
#[must_use]
pub fn exec_quote(path: &Path) -> String {
    let mut out = String::from("\"");
    for c in path.display().to_string().chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// The desktop file content for `appimage`.
#[must_use]
pub fn desktop_entry(appimage: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Rooty\nExec={} %u\nTerminal=false\nNoDisplay=true\nMimeType={SCHEME_MIME};\n",
        exec_quote(appimage)
    )
}

fn write(path: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    rooty_fsutil::write_atomic(path, contents).map_err(io::Error::other)
}

/// Whether Rooty is the registered handler.
#[must_use]
pub fn is_registered(loc: &Locations, mime: &dyn MimeDefaults) -> bool {
    loc.appimage.is_some()
        && loc.desktop_file().is_file()
        && mime.query(SCHEME_MIME).as_deref() == Some(DESKTOP_FILE)
}

/// Registers the running `AppImage`. Does nothing outside an `AppImage`.
///
/// # Errors
/// Writing the files or setting the default failed.
pub fn register(loc: &Locations, mime: &dyn MimeDefaults) -> io::Result<()> {
    let Some(appimage) = &loc.appimage else {
        return Ok(());
    };
    if let Some(previous) = mime.query(SCHEME_MIME).filter(|p| p != DESKTOP_FILE) {
        write(&loc.previous_file(), previous.as_bytes())?;
    }
    write(&loc.desktop_file(), desktop_entry(appimage).as_bytes())?;
    mime.set(SCHEME_MIME, DESKTOP_FILE)
}

/// Removes the registration and restores the previous default. Does nothing outside an
/// `AppImage`.
///
/// # Errors
/// Removing the file or restoring the default failed.
pub fn unregister(loc: &Locations, mime: &dyn MimeDefaults) -> io::Result<()> {
    if loc.appimage.is_none() {
        return Ok(());
    }
    match std::fs::remove_file(loc.desktop_file()) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let previous = std::fs::read_to_string(loc.previous_file())
        .ok()
        .map(|s| s.trim().to_owned());
    // Restore only while Rooty is still the default: a handler chosen since is left alone.
    let still_ours = mime
        .query(SCHEME_MIME)
        .as_deref()
        .is_none_or(|current| current == DESKTOP_FILE);
    if let Some(previous) = previous.filter(|p| !p.is_empty() && still_ours) {
        mime.set(SCHEME_MIME, &previous)?;
    }
    let _ = std::fs::remove_file(loc.previous_file());
    Ok(())
}
