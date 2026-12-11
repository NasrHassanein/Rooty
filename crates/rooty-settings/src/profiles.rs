//! Appearance profiles and per-host terminal choices (FR-017e, FR-017g; data-model.md
//! `AppearanceProfile.name`, `AppearanceProfile.font_family`, `AppearanceProfile.font_size`,
//! `AppearanceProfile.theme`, `AppearanceProfile.cursor_style`, `AppearanceProfile.cursor_blink`,
//! `HostTerminalPrefs.clipboard_write`, `HostTerminalPrefs.paste_warning`,
//! `HostTerminalPrefs.profile`). Storage is `[terminal]` in settings.toml (`settings.rs`); this
//! module resolves what a tab uses and keeps names and references consistent.

use crate::settings::{
    ClipboardWrite, DEFAULT_NAME, HostTerminal, PasteWarning, Profile, TerminalSettings, limits,
};

/// Theme used when a profile names one that no longer exists.
pub const FALLBACK_THEME: &str = "rooty-classic";
/// Bytes per terminal cell (`alacritty_terminal` 0.26 `Cell`).
pub const CELL_BYTES: u64 = 24;
/// Bytes of bookkeeping per line.
pub const ROW_OVERHEAD_BYTES: u64 = 32;
/// Columns assumed for the memory estimate (SC-012).
pub const ESTIMATE_COLUMNS: u64 = 80;

/// What a tab of a host uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// Profile name actually used.
    pub name: String,
    /// The profile, with its theme replaced by [`FALLBACK_THEME`] if that theme is gone.
    pub profile: Profile,
}

/// The profile for a host: its own if set and existing, else the default profile, else
/// `Default`. `theme_exists` says whether a theme id is installed.
#[must_use]
pub fn resolve(t: &TerminalSettings, host: &str, theme_exists: &dyn Fn(&str) -> bool) -> Resolved {
    let wanted = t.hosts.get(host).and_then(|h| h.profile.as_deref());
    let (name, profile) = [wanted, Some(t.default_profile.as_str()), Some(DEFAULT_NAME)]
        .into_iter()
        .flatten()
        .find_map(|n| t.profiles.get(n).map(|p| (n.to_owned(), p.clone())))
        .unwrap_or_else(|| (DEFAULT_NAME.to_owned(), Profile::default()));
    let mut profile = profile;
    if !theme_exists(&profile.theme) {
        profile.theme = FALLBACK_THEME.into();
    }
    Resolved { name, profile }
}

/// Approximate memory one tab's scrollback may use, in bytes, at [`ESTIMATE_COLUMNS`].
#[must_use]
pub fn scrollback_bytes(lines: u32) -> u64 {
    u64::from(lines) * (ESTIMATE_COLUMNS * CELL_BYTES + ROW_OVERHEAD_BYTES)
}

/// [`scrollback_bytes`] in whole megabytes (rounded up), for the label next to the setting.
#[must_use]
pub fn scrollback_megabytes(lines: u32) -> u64 {
    scrollback_bytes(lines).div_ceil(1_000_000)
}

/// Clamps a scrollback length into the allowed range.
#[must_use]
pub fn clamp_scrollback(lines: i64) -> u32 {
    let r = limits::SCROLLBACK;
    u32::try_from(lines.clamp(*r.start(), *r.end())).unwrap_or(10_000)
}

/// Why a profile change was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileError {
    /// Not 1–40 characters.
    BadName,
    /// Another profile has this name.
    Taken,
    /// No such profile.
    Unknown,
    /// `Default` cannot be renamed or deleted.
    IsDefault,
    /// Font size outside 6–72.
    BadFontSize,
}

impl ProfileError {
    /// Fluent id of the message.
    #[must_use]
    pub fn message_id(&self) -> &'static str {
        match self {
            Self::BadName => "profile-error-name",
            Self::Taken => "profile-error-taken",
            Self::Unknown => "profile-error-unknown",
            Self::IsDefault => "profile-error-default",
            Self::BadFontSize => "profile-error-font-size",
        }
    }
}

fn check_name(t: &TerminalSettings, name: &str) -> Result<(), ProfileError> {
    if !limits::NAME_CHARS.contains(&name.chars().count()) || name.trim() != name {
        return Err(ProfileError::BadName);
    }
    if t.profiles.keys().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err(ProfileError::Taken);
    }
    Ok(())
}

/// Adds or replaces a profile's values (not its name).
///
/// # Errors
/// Bad name, name taken (when adding), or font size out of range.
pub fn save(t: &mut TerminalSettings, name: &str, profile: Profile) -> Result<(), ProfileError> {
    if !limits::FONT_SIZE.contains(&i64::from(profile.font_size)) {
        return Err(ProfileError::BadFontSize);
    }
    if !t.profiles.contains_key(name) {
        check_name(t, name)?;
    }
    t.profiles.insert(name.to_owned(), profile);
    Ok(())
}

/// Renames a profile; hosts and the default that used it follow.
///
/// # Errors
/// `Default`, unknown, bad or taken new name.
pub fn rename(t: &mut TerminalSettings, from: &str, to: &str) -> Result<(), ProfileError> {
    if from == DEFAULT_NAME {
        return Err(ProfileError::IsDefault);
    }
    if !t.profiles.contains_key(from) {
        return Err(ProfileError::Unknown);
    }
    if from == to {
        return Ok(());
    }
    if !from.eq_ignore_ascii_case(to) {
        check_name(t, to)?;
    } else if !limits::NAME_CHARS.contains(&to.chars().count()) || to.trim() != to {
        return Err(ProfileError::BadName);
    }
    if let Some(p) = t.profiles.remove(from) {
        t.profiles.insert(to.to_owned(), p);
    }
    for h in t.hosts.values_mut() {
        if h.profile.as_deref() == Some(from) {
            h.profile = Some(to.to_owned());
        }
    }
    if t.default_profile == from {
        to.clone_into(&mut t.default_profile);
    }
    Ok(())
}

/// Deletes a profile; hosts that used it fall back to the default profile, and if it was
/// the default, `Default` becomes the default. Returns the hosts that were using it.
///
/// # Errors
/// `Default` or unknown.
pub fn delete(t: &mut TerminalSettings, name: &str) -> Result<Vec<String>, ProfileError> {
    if name == DEFAULT_NAME {
        return Err(ProfileError::IsDefault);
    }
    if t.profiles.remove(name).is_none() {
        return Err(ProfileError::Unknown);
    }
    let mut affected = Vec::new();
    for (alias, h) in &mut t.hosts {
        if h.profile.as_deref() == Some(name) {
            h.profile = None;
            affected.push(alias.clone());
        }
    }
    if t.default_profile == name {
        DEFAULT_NAME.clone_into(&mut t.default_profile);
    }
    Ok(affected)
}

/// Hosts using a theme (directly via their profile, or via the default profile): shown before
/// an imported theme is deleted.
#[must_use]
pub fn profiles_using_theme(t: &TerminalSettings, theme: &str) -> Vec<String> {
    t.profiles
        .iter()
        .filter(|(_, p)| p.theme == theme)
        .map(|(n, _)| n.clone())
        .collect()
}

fn host<'a>(t: &'a mut TerminalSettings, alias: &str) -> &'a mut HostTerminal {
    t.hosts.entry(alias.to_owned()).or_default()
}

/// Assigns a profile to a host (`None` = default profile).
///
/// # Errors
/// Unknown profile.
pub fn set_host_profile(
    t: &mut TerminalSettings,
    alias: &str,
    profile: Option<&str>,
) -> Result<(), ProfileError> {
    if let Some(p) = profile
        && !t.profiles.contains_key(p)
    {
        return Err(ProfileError::Unknown);
    }
    host(t, alias).profile = profile.map(str::to_owned);
    Ok(())
}

/// Stores the host's clipboard choice (from the OSC 52 question or settings).
pub fn set_clipboard(t: &mut TerminalSettings, alias: &str, choice: ClipboardWrite) {
    host(t, alias).clipboard_write = choice;
}

/// Stores the host's paste-warning choice.
pub fn set_paste_warning(t: &mut TerminalSettings, alias: &str, choice: PasteWarning) {
    host(t, alias).paste_warning = choice;
}

/// The host's choices (defaults when it has none).
#[must_use]
pub fn host_prefs(t: &TerminalSettings, alias: &str) -> HostTerminal {
    t.hosts.get(alias).cloned().unwrap_or_default()
}
