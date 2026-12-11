//! The terminal settings page (FR-010d, FR-017e, FR-017g): font, cursor, scrollback with a
//! memory estimate, themes and their import, appearance profiles, output announcements for
//! screen readers, and per-host clipboard and paste choices. Changes apply to
//! [`TerminalSettings`]; the caller saves.

use std::path::Path;

use rooty_settings::profiles::{self, ProfileError};
use rooty_settings::settings::{
    ClipboardWrite, CursorStyle, DEFAULT_NAME, PasteWarning, Profile, TerminalSettings, limits,
};
use rooty_settings::themes::{self, Library, Theme};

use crate::i18n::I18n;

/// Cursor choices with their labels.
#[must_use]
pub fn cursor_choices(i18n: &I18n) -> Vec<(CursorStyle, String)> {
    CursorStyle::ALL
        .iter()
        .map(|c| (*c, i18n.tr(&format!("cursor-{}", c.as_str()), &[])))
        .collect()
}

/// Font sizes offered.
#[must_use]
pub fn font_sizes() -> std::ops::RangeInclusive<u32> {
    let r = limits::FONT_SIZE;
    u32::try_from(*r.start()).unwrap_or(6)..=u32::try_from(*r.end()).unwrap_or(72)
}

/// Sets the scrollback from what the user typed (clamped to 1,000–100,000) and returns the
/// stored value with "about N MB per tab".
pub fn set_scrollback(t: &mut TerminalSettings, typed: i64, i18n: &I18n) -> (u32, String) {
    let lines = profiles::clamp_scrollback(typed);
    t.scrollback_lines = lines;
    (lines, scrollback_estimate(lines, i18n))
}

/// "about N MB per tab" for `lines`.
#[must_use]
pub fn scrollback_estimate(lines: u32, i18n: &I18n) -> String {
    let mb = profiles::scrollback_megabytes(lines).max(1);
    i18n.tr("scrollback-estimate", &[("mb", mb.into())])
}

/// Imports a theme file into `dir` and returns the new themes, or the reason in words.
///
/// # Errors
/// The import failed (message shown on the page), or the file could not be stored.
pub fn import_theme(
    dir: &Path,
    file: &Path,
    library: &Library,
    i18n: &I18n,
) -> Result<Vec<Theme>, String> {
    let bytes = std::fs::read(file)
        .map_err(|e| i18n.tr_text("theme-error-parse", &[("reason", e.to_string())]))?;
    let imported = themes::import(file, &bytes, &|id| library.get(id).is_some()).map_err(|e| {
        let (id, arg) = e.message();
        let args: Vec<(&str, String)> = arg.into_iter().collect();
        i18n.tr_text(id, &args)
    })?;
    for t in &imported {
        themes::save_imported(dir, t)
            .map_err(|e| i18n.tr_text("theme-error-parse", &[("reason", format!("{e:?}"))]))?;
    }
    Ok(imported)
}

fn profile_error(e: &ProfileError, i18n: &I18n) -> String {
    i18n.tr(e.message_id(), &[])
}

/// Creates a profile named `name` with `values`.
///
/// # Errors
/// The message for a bad or taken name, or a font size out of range.
pub fn create_profile(
    t: &mut TerminalSettings,
    name: &str,
    values: Profile,
    i18n: &I18n,
) -> Result<(), String> {
    if t.profiles.contains_key(name) {
        return Err(profile_error(&ProfileError::Taken, i18n));
    }
    profiles::save(t, name, values).map_err(|e| profile_error(&e, i18n))
}

/// Changes a profile's values.
///
/// # Errors
/// Unknown profile or font size out of range.
pub fn update_profile(
    t: &mut TerminalSettings,
    name: &str,
    values: Profile,
    i18n: &I18n,
) -> Result<(), String> {
    if !t.profiles.contains_key(name) {
        return Err(profile_error(&ProfileError::Unknown, i18n));
    }
    profiles::save(t, name, values).map_err(|e| profile_error(&e, i18n))
}

/// Deletes a profile; hosts that used it fall back to the default profile. Returns what to
/// tell the user about them (empty when none).
///
/// # Errors
/// `Default`, or unknown profile.
pub fn delete_profile(t: &mut TerminalSettings, name: &str, i18n: &I18n) -> Result<String, String> {
    let affected = profiles::delete(t, name).map_err(|e| profile_error(&e, i18n))?;
    if affected.is_empty() {
        return Ok(String::new());
    }
    Ok(i18n.tr_text(
        "profile-deleted-hosts",
        &[
            ("count", affected.len().to_string()),
            ("hosts", affected.join(", ")),
        ],
    ))
}

/// The profile names, `Default` first.
#[must_use]
pub fn profile_names(t: &TerminalSettings) -> Vec<String> {
    let mut names: Vec<String> = t
        .profiles
        .keys()
        .filter(|n| *n != DEFAULT_NAME)
        .cloned()
        .collect();
    names.insert(0, DEFAULT_NAME.to_owned());
    names
}

/// Turns screen-reader announcements of new output on or off (FR-010d).
pub fn set_announce_output(t: &mut TerminalSettings, on: bool) {
    t.announce_output = on;
}

/// A host with its own clipboard or paste choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostChoiceRow {
    /// Alias.
    pub host: String,
    /// Clipboard writes by remote programs.
    pub clipboard: ClipboardWrite,
    /// Paste warning.
    pub paste: PasteWarning,
    /// Its profile, if not the default.
    pub profile: Option<String>,
    /// The host is no longer in the SSH config.
    pub orphaned: bool,
}

/// Hosts with choices that differ from the defaults, by alias.
#[must_use]
pub fn host_choices(t: &TerminalSettings, in_config: &dyn Fn(&str) -> bool) -> Vec<HostChoiceRow> {
    t.hosts
        .iter()
        .filter(|(_, h)| {
            h.clipboard_write != ClipboardWrite::default()
                || h.paste_warning != PasteWarning::default()
                || h.profile.is_some()
        })
        .map(|(alias, h)| HostChoiceRow {
            host: alias.clone(),
            clipboard: h.clipboard_write,
            paste: h.paste_warning,
            profile: h.profile.clone(),
            orphaned: !in_config(alias),
        })
        .collect()
}

/// Labels of the clipboard choices.
#[must_use]
pub fn clipboard_choices(i18n: &I18n) -> Vec<(ClipboardWrite, String)> {
    ClipboardWrite::ALL
        .iter()
        .map(|c| {
            (
                *c,
                i18n.tr(&format!("clipboard-choice-{}", c.as_str()), &[]),
            )
        })
        .collect()
}

/// Labels of the paste choices.
#[must_use]
pub fn paste_choices(i18n: &I18n) -> Vec<(PasteWarning, String)> {
    PasteWarning::ALL
        .iter()
        .map(|c| (*c, i18n.tr(&format!("paste-choice-{}", c.as_str()), &[])))
        .collect()
}
