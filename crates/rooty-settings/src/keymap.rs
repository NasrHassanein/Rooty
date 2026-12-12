//! Keyboard shortcut overrides (FR-010f; contracts/keyboard-shortcuts.md; data-model.md
//! `Keymap`). Only changes are stored. Rules are checked when a binding is set and when a file
//! is imported, so a saved keymap is always valid. The table of actions and their default
//! shortcuts belongs to the app and is passed in as [`Known`].

use std::collections::BTreeMap;
use std::fmt;

use toml::{Table, Value};

/// File name in the config folder.
pub const FILE_NAME: &str = "keymap.toml";
/// Supported `schema_version`.
pub const SCHEMA_VERSION: u32 = 1;
/// Actions that always keep a shortcut (FR-010a).
pub const MUST_STAY_BOUND: &[&str] = &["workspace::CycleFocus", "hosts::Focus"];

/// An action and its default shortcuts, as the app defines them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known {
    /// Action id.
    pub id: &'static str,
    /// Default on macOS.
    pub macos: Option<&'static str>,
    /// Default on Windows and Linux.
    pub other: Option<&'static str>,
}

/// One key combination.
#[allow(clippy::struct_excessive_bools)] // four independent modifier keys
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Keystroke {
    /// Cmd (macOS only).
    pub cmd: bool,
    /// Ctrl.
    pub ctrl: bool,
    /// Alt (Option on macOS).
    pub alt: bool,
    /// Shift.
    pub shift: bool,
    /// The key: an upper-case letter, a digit or symbol, or a name such as `Tab`, `PageDown`, `F4`.
    pub key: String,
}

const NAMED: &[&str] = &[
    "Tab",
    "Enter",
    "Space",
    "Escape",
    "Backspace",
    "Delete",
    "Insert",
    "Up",
    "Down",
    "Left",
    "Right",
    "Home",
    "End",
    "PageUp",
    "PageDown",
];

fn parse_key(token: &str) -> Option<String> {
    let mut chars = token.chars();
    let (first, rest) = (chars.next()?, chars.next());
    if rest.is_none() {
        return (!first.is_whitespace() && !first.is_control())
            .then(|| first.to_uppercase().collect());
    }
    if let Some(n) = token
        .strip_prefix(['F', 'f'])
        .and_then(|n| n.parse::<u8>().ok())
    {
        return (1..=24).contains(&n).then(|| format!("F{n}"));
    }
    let lower = token.to_ascii_lowercase();
    let alias = match lower.as_str() {
        "esc" => "escape",
        "return" => "enter",
        "del" => "delete",
        "pgup" => "pageup",
        "pgdn" | "pagedn" => "pagedown",
        other => other,
    };
    NAMED
        .iter()
        .find(|n| n.eq_ignore_ascii_case(alias))
        .map(|n| (*n).to_owned())
}

impl Keystroke {
    /// Parses `Ctrl+Shift+K`, `Cmd+Option+T`, `Ctrl+Tab`, `Ctrl+Shift++` … Modifier and key
    /// names are case-insensitive; `Option` means Alt; `Super`/`Meta`/`Win` are not accepted.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (mods, key) = if text == "+" {
            (None, "+")
        } else if let Some(before) = text.strip_suffix("++") {
            // `Ctrl+Shift++`: the key is the plus sign.
            (Some(before), "+")
        } else {
            match text.rsplit_once('+') {
                Some((m, k)) => (Some(m), k),
                None => (None, text),
            }
        };
        let mut stroke = Self {
            cmd: false,
            ctrl: false,
            alt: false,
            shift: false,
            key: parse_key(key)?,
        };
        for m in mods.into_iter().flat_map(|m| m.split('+')) {
            let flag = match m.trim().to_ascii_lowercase().as_str() {
                "cmd" | "command" => &mut stroke.cmd,
                "ctrl" | "control" => &mut stroke.ctrl,
                "alt" | "option" => &mut stroke.alt,
                "shift" => &mut stroke.shift,
                _ => return None,
            };
            if std::mem::replace(flag, true) {
                return None; // the same modifier twice
            }
        }
        Some(stroke)
    }

    /// The canonical text; `macos` writes Option instead of Alt.
    #[must_use]
    pub fn text(&self, macos: bool) -> String {
        let mut parts = Vec::new();
        if self.cmd {
            parts.push("Cmd");
        }
        if self.ctrl {
            parts.push("Ctrl");
        }
        // Apple lists Option before Shift; the contract lists Shift before Alt elsewhere.
        let (alt, shift) = (if macos { "Option" } else { "Alt" }, "Shift");
        let tail = if macos {
            [(self.alt, alt), (self.shift, shift)]
        } else {
            [(self.shift, shift), (self.alt, alt)]
        };
        parts.extend(tail.into_iter().filter(|(on, _)| *on).map(|(_, n)| n));
        parts.push(&self.key);
        parts.join("+")
    }

    fn has_modifier(&self) -> bool {
        self.cmd || self.ctrl || self.alt || self.shift
    }

    /// Standard macOS system shortcuts that Rooty never takes over.
    fn is_macos_reserved(&self) -> bool {
        let k = self.key.as_str();
        let only = |cmd, ctrl, alt, shift| {
            self.cmd == cmd && self.ctrl == ctrl && self.alt == alt && self.shift == shift
        };
        (only(true, false, false, false) && matches!(k, "M" | "H" | "Tab" | "Space" | "`"))
            || (only(true, false, false, true) && matches!(k, "Tab" | "3" | "4" | "5"))
            || (only(true, false, true, false) && matches!(k, "Escape" | "H" | "D"))
            || (only(true, true, false, false) && matches!(k, "Q" | "Space" | "F"))
    }
}

impl fmt::Display for Keystroke {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text(false))
    }
}

/// Why a binding was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeymapError {
    /// The text is not a key combination.
    Syntax(String),
    /// No such action.
    UnknownAction(String),
    /// Plain Ctrl+key on Windows/Linux: it must reach the terminal (FR-010a).
    PlainCtrl(String),
    /// Cmd is a macOS key.
    CmdOnOtherPlatform(String),
    /// A standard macOS system shortcut.
    MacosReserved(String),
    /// This action must keep a shortcut.
    MustStayBound(String),
}

impl KeymapError {
    /// Fluent id of the explanation.
    #[must_use]
    pub fn message_id(&self) -> &'static str {
        match self {
            Self::Syntax(_) => "keymap-error-syntax",
            Self::UnknownAction(_) => "keymap-error-unknown-action",
            Self::PlainCtrl(_) => "keymap-error-plain-ctrl",
            Self::CmdOnOtherPlatform(_) => "keymap-error-cmd",
            Self::MacosReserved(_) => "keymap-error-reserved",
            Self::MustStayBound(_) => "keymap-error-must-stay-bound",
        }
    }

    /// The text or action the explanation names (Fluent argument `item`).
    #[must_use]
    pub fn item(&self) -> &str {
        match self {
            Self::Syntax(s)
            | Self::UnknownAction(s)
            | Self::PlainCtrl(s)
            | Self::CmdOnOtherPlatform(s)
            | Self::MacosReserved(s)
            | Self::MustStayBound(s) => s,
        }
    }
}

/// Two actions on the same shortcut (allowed, but warned about).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Duplicate {
    /// The shortcut.
    pub keystroke: Keystroke,
    /// The actions sharing it, in table order.
    pub actions: Vec<String>,
}

/// An import entry that was not applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skipped {
    /// The action named in the file.
    pub action: String,
    /// Which platform's entry (`macos` or `other`), if one entry was the problem.
    pub slot: Option<&'static str>,
    /// Why.
    pub reason: KeymapError,
}

/// A built-in set of shortcuts resembling another terminal (FR-010f).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Preset {
    /// Rooty's own table.
    #[default]
    Default,
    /// Windows Terminal.
    WindowsTerminal,
    /// GNOME Terminal.
    GnomeTerminal,
    /// iTerm2.
    Iterm2,
}

impl Preset {
    /// All presets, in menu order.
    pub const ALL: [Self; 4] = [
        Self::Default,
        Self::WindowsTerminal,
        Self::GnomeTerminal,
        Self::Iterm2,
    ];

    /// The name stored in the file.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::WindowsTerminal => "windows-terminal",
            Self::GnomeTerminal => "gnome-terminal",
            Self::Iterm2 => "iterm2",
        }
    }

    /// Reads a stored name.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.as_str() == s)
    }

    /// Fluent id of the preset's name.
    #[must_use]
    pub fn title_id(self) -> String {
        format!("keymap-preset-{}", self.as_str())
    }
}

/// Preset rows: (action, shortcut in the preset's own platform's notation).
const WINDOWS_TERMINAL: &[(&str, &str)] = &[
    ("host_switcher::Toggle", "Ctrl+Shift+T"),
    ("hosts::EditTags", "Ctrl+Shift+Alt+T"),
    ("tabs::Close", "Ctrl+Shift+W"),
    ("tabs::Next", "Ctrl+Tab"),
    ("tabs::Prev", "Ctrl+Shift+Tab"),
    ("hosts::Search", "Ctrl+Shift+F"),
    ("command_palette::Toggle", "Ctrl+Shift+P"),
    ("terminal::Copy", "Ctrl+Shift+C"),
    ("terminal::Paste", "Ctrl+Shift+V"),
];
const GNOME_TERMINAL: &[(&str, &str)] = &[
    ("host_switcher::Toggle", "Ctrl+Shift+T"),
    ("hosts::EditTags", "Ctrl+Shift+Alt+T"),
    ("tabs::Close", "Ctrl+Shift+W"),
    ("tabs::Next", "Ctrl+Shift+PageDown"),
    ("tabs::Prev", "Ctrl+Shift+PageUp"),
    ("hosts::Search", "Ctrl+Shift+F"),
    ("command_palette::Toggle", "Ctrl+Shift+P"),
    ("terminal::Copy", "Ctrl+Shift+C"),
    ("terminal::Paste", "Ctrl+Shift+V"),
];
const ITERM2: &[(&str, &str)] = &[
    ("host_switcher::Toggle", "Cmd+T"),
    ("hosts::EditTags", "Cmd+Option+T"),
    ("tabs::Close", "Cmd+W"),
    ("tabs::Next", "Cmd+Shift+]"),
    ("tabs::Prev", "Cmd+Shift+["),
    ("hosts::Search", "Cmd+F"),
    ("command_palette::Toggle", "Cmd+Shift+O"),
    ("terminal::Copy", "Cmd+C"),
    ("terminal::Paste", "Cmd+V"),
];

/// Ctrl+Shift → Cmd (the Windows Terminal and GNOME presets on macOS). Shortcuts that would
/// become a system shortcut, and tab switching, keep their default.
fn to_macos(stroke: &Keystroke) -> Option<Keystroke> {
    if !(stroke.ctrl && stroke.shift) || stroke.key == "Tab" {
        return None;
    }
    let out = Keystroke {
        cmd: true,
        ctrl: false,
        shift: false,
        ..stroke.clone()
    };
    (!out.is_macos_reserved()).then_some(out)
}

/// Cmd → Ctrl+Shift (the iTerm2 preset on Windows and Linux).
fn to_other(stroke: &Keystroke) -> Keystroke {
    Keystroke {
        cmd: false,
        ctrl: true,
        shift: true,
        ..stroke.clone()
    }
}

impl Preset {
    fn rows(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Default => &[],
            Self::WindowsTerminal => WINDOWS_TERMINAL,
            Self::GnomeTerminal => GNOME_TERMINAL,
            Self::Iterm2 => ITERM2,
        }
    }

    /// The preset's shortcut for `action` on this platform, if it changes it.
    fn shortcut(self, action: &str, macos: bool) -> Option<Keystroke> {
        let (_, text) = self.rows().iter().find(|(id, _)| *id == action)?;
        let stroke = Keystroke::parse(text)?;
        let native_macos = self == Self::Iterm2;
        match (native_macos, macos) {
            (true, true) | (false, false) => Some(stroke),
            (false, true) => to_macos(&stroke),
            (true, false) => Some(to_other(&stroke)),
        }
    }
}

/// One platform's override of an action.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Binding {
    /// macOS: a shortcut, or `""` for none.
    pub macos: Option<String>,
    /// Windows and Linux: a shortcut, or `""` for none.
    pub other: Option<String>,
}

/// The user's keymap: a preset plus overrides.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keymap {
    /// The preset in use.
    pub preset: Preset,
    /// Overrides by action id.
    pub bindings: BTreeMap<String, Binding>,
}

fn slot(macos: bool) -> &'static str {
    if macos { "macos" } else { "other" }
}

/// Checks a shortcut for `action` on one platform. `""` means no shortcut.
///
/// # Errors
///
/// See [`KeymapError`].
pub fn validate(
    known: &[Known],
    macos: bool,
    action: &str,
    text: &str,
) -> Result<Option<Keystroke>, KeymapError> {
    if !known.iter().any(|k| k.id == action) {
        return Err(KeymapError::UnknownAction(action.to_owned()));
    }
    if text.trim().is_empty() {
        return if MUST_STAY_BOUND.contains(&action) {
            Err(KeymapError::MustStayBound(action.to_owned()))
        } else {
            Ok(None)
        };
    }
    let stroke = Keystroke::parse(text).ok_or_else(|| KeymapError::Syntax(text.to_owned()))?;
    if macos {
        if !stroke.has_modifier() || stroke.is_macos_reserved() {
            return Err(KeymapError::MacosReserved(text.to_owned()));
        }
    } else {
        if stroke.cmd {
            return Err(KeymapError::CmdOnOtherPlatform(text.to_owned()));
        }
        if stroke.ctrl && !stroke.shift && stroke.key != "Tab" {
            return Err(KeymapError::PlainCtrl(text.to_owned()));
        }
    }
    Ok(Some(stroke))
}

impl Keymap {
    /// The shortcut of every known action on this platform: defaults, then the preset, then
    /// the user's overrides. `None` is an action without a shortcut.
    #[must_use]
    pub fn effective(&self, known: &[Known], macos: bool) -> Vec<(String, Option<Keystroke>)> {
        known
            .iter()
            .map(|k| {
                let own = self.bindings.get(k.id).and_then(|b| {
                    if macos {
                        b.macos.as_ref()
                    } else {
                        b.other.as_ref()
                    }
                });
                let stroke = match own {
                    Some(text) => Keystroke::parse(text),
                    None => self.preset.shortcut(k.id, macos).or_else(|| {
                        let default = if macos { k.macos } else { k.other };
                        default.and_then(Keystroke::parse)
                    }),
                };
                (k.id.to_owned(), stroke)
            })
            .collect()
    }

    /// Shortcuts shared by several actions on this platform.
    #[must_use]
    pub fn duplicates(&self, known: &[Known], macos: bool) -> Vec<Duplicate> {
        let mut seen: Vec<Duplicate> = Vec::new();
        for (id, stroke) in self.effective(known, macos) {
            let Some(stroke) = stroke else { continue };
            match seen.iter_mut().find(|d| d.keystroke == stroke) {
                Some(d) => d.actions.push(id),
                None => seen.push(Duplicate {
                    keystroke: stroke,
                    actions: vec![id],
                }),
            }
        }
        seen.retain(|d| d.actions.len() > 1);
        seen
    }

    /// Sets one platform's shortcut for an action (`""` removes it). Returns the other
    /// actions that now share the shortcut, to warn about; nothing is refused for that.
    ///
    /// # Errors
    ///
    /// The binding breaks a rule; nothing is changed.
    pub fn set(
        &mut self,
        known: &[Known],
        macos: bool,
        action: &str,
        text: &str,
    ) -> Result<Vec<String>, KeymapError> {
        let stroke = validate(known, macos, action, text)?;
        let entry = self.bindings.entry(action.to_owned()).or_default();
        let value = stroke.as_ref().map_or_else(String::new, |s| s.text(macos));
        if macos {
            entry.macos = Some(value);
        } else {
            entry.other = Some(value);
        }
        Ok(stroke.map_or_else(Vec::new, |s| {
            self.duplicates(known, macos)
                .into_iter()
                .find(|d| d.keystroke == s)
                .map_or_else(Vec::new, |d| {
                    d.actions.into_iter().filter(|a| a != action).collect()
                })
        }))
    }

    /// Removes the user's shortcuts for one action: it follows the preset again.
    pub fn reset_action(&mut self, action: &str) {
        self.bindings.remove(action);
    }

    /// Removes every override and goes back to the default preset.
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    /// Reads a loaded table (without `schema_version`). Entries that break a rule are skipped
    /// and listed, the rest apply.
    #[must_use]
    pub fn from_table(known: &[Known], table: &Table) -> (Self, Vec<Skipped>) {
        let mut keymap = Self {
            preset: table
                .get("preset")
                .and_then(Value::as_str)
                .and_then(Preset::parse)
                .unwrap_or_default(),
            bindings: BTreeMap::new(),
        };
        let mut skipped = Vec::new();
        let entries = table.get("bindings").and_then(Value::as_table);
        for (action, value) in entries.into_iter().flatten() {
            if !known.iter().any(|k| k.id == action) {
                skipped.push(Skipped {
                    action: action.clone(),
                    slot: None,
                    reason: KeymapError::UnknownAction(action.clone()),
                });
                continue;
            }
            for macos in [true, false] {
                let Some(text) = value.get(slot(macos)).and_then(Value::as_str) else {
                    continue;
                };
                match validate(known, macos, action, text) {
                    Ok(stroke) => {
                        let entry = keymap.bindings.entry(action.clone()).or_default();
                        let v = stroke.map_or_else(String::new, |s| s.text(macos));
                        if macos {
                            entry.macos = Some(v);
                        } else {
                            entry.other = Some(v);
                        }
                    }
                    Err(reason) => skipped.push(Skipped {
                        action: action.clone(),
                        slot: Some(slot(macos)),
                        reason,
                    }),
                }
            }
        }
        (keymap, skipped)
    }

    /// The table to save (without `schema_version`): only the overrides.
    #[must_use]
    pub fn to_table(&self) -> Table {
        let mut t = Table::new();
        t.insert("preset".into(), self.preset.as_str().into());
        let mut bindings = Table::new();
        for (id, b) in &self.bindings {
            let mut e = Table::new();
            if let Some(m) = &b.macos {
                e.insert("macos".into(), m.clone().into());
            }
            if let Some(o) = &b.other {
                e.insert("other".into(), o.clone().into());
            }
            if !e.is_empty() {
                bindings.insert(id.clone(), Value::Table(e));
            }
        }
        t.insert("bindings".into(), Value::Table(bindings));
        t
    }

    /// Everything in effect, as a file another install can import (FR-010f).
    #[must_use]
    pub fn export(&self, known: &[Known]) -> String {
        let mut t = Table::new();
        t.insert("schema_version".into(), i64::from(SCHEMA_VERSION).into());
        t.insert("preset".into(), self.preset.as_str().into());
        let (mac, other) = (self.effective(known, true), self.effective(known, false));
        let mut bindings = Table::new();
        for ((id, m), (_, o)) in mac.into_iter().zip(other) {
            let mut e = Table::new();
            e.insert(
                "macos".into(),
                m.map_or_else(String::new, |s| s.text(true)).into(),
            );
            e.insert(
                "other".into(),
                o.map_or_else(String::new, |s| s.text(false)).into(),
            );
            bindings.insert(id, Value::Table(e));
        }
        t.insert("bindings".into(), Value::Table(bindings));
        t.to_string()
    }

    /// Reads an exported file.
    ///
    /// # Errors
    ///
    /// The text is not TOML (nothing is imported); entries that break a rule are returned in
    /// the list instead.
    pub fn import(known: &[Known], text: &str) -> Result<(Self, Vec<Skipped>), String> {
        let table: Table = text.parse().map_err(|e: toml::de::Error| e.to_string())?;
        Ok(Self::from_table(known, &table))
    }
}
