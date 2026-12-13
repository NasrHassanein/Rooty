//! The terminal sequence policy (FR-017e): what the remote host may make the terminal do.
//! Capability and cursor-position replies are allowed (programs such as vim and tmux need
//! them); clipboard writes follow the per-host choice; clipboard reads, colour and size
//! queries are never answered; titles are applied after removing control characters;
//! hyperlinks open only after an explicit action that shows the full target first; pastes
//! with line breaks or control characters warn first unless bracketed paste is on.

use alacritty_terminal::event::Event;
use rooty_settings::settings::{ClipboardWrite, PasteWarning};

/// Longest title applied.
pub const MAX_TITLE_CHARS: usize = 256;

/// What to do with one emulator event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Write this reply to the PTY (terminal capability and cursor reports).
    Reply(String),
    /// Put this text on the clipboard now.
    CopyToClipboard(String),
    /// Ask "Allow once / Deny / Always allow for this host" about this text.
    AskClipboard(String),
    /// Set the tab's remote title (shown next to the alias).
    Title(String),
    /// Clear the remote title.
    ResetTitle,
    /// Ring the bell.
    Bell,
    /// Redraw.
    Redraw,
    /// Do nothing (refused or not relevant).
    Ignore,
}

/// Decides what an emulator event may do. `clipboard` is the host's choice.
#[must_use]
pub fn decide(event: Event, clipboard: ClipboardWrite) -> Action {
    match event {
        Event::PtyWrite(reply) => Action::Reply(reply),
        Event::ClipboardStore(_, text) => match clipboard {
            ClipboardWrite::Allow => Action::CopyToClipboard(text),
            ClipboardWrite::Ask => Action::AskClipboard(text),
            ClipboardWrite::Deny => Action::Ignore,
        },
        Event::Title(t) => {
            let clean: String = t
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_TITLE_CHARS)
                .collect();
            if clean.trim().is_empty() {
                Action::ResetTitle
            } else {
                Action::Title(clean)
            }
        }
        Event::ResetTitle => Action::ResetTitle,
        Event::Bell => Action::Bell,
        Event::Wakeup | Event::MouseCursorDirty | Event::CursorBlinkingChange => Action::Redraw,
        // Clipboard reads, colour and text-area size queries report local state: refused.
        _ => Action::Ignore,
    }
}

/// The user's answer to the clipboard question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardAnswer {
    /// Copy this time only.
    AllowOnce,
    /// Do not copy; do not ask again for this host.
    Deny,
    /// Copy, and always allow for this host.
    AlwaysAllow,
}

impl ClipboardAnswer {
    /// Whether to copy now, and the host choice to store (if it changes).
    #[must_use]
    pub fn apply(self) -> (bool, Option<ClipboardWrite>) {
        match self {
            Self::AllowOnce => (true, None),
            Self::Deny => (false, Some(ClipboardWrite::Deny)),
            Self::AlwaysAllow => (true, Some(ClipboardWrite::Allow)),
        }
    }
}

const BRACKET_START: &str = "\u{1b}[200~";
const BRACKET_END: &str = "\u{1b}[201~";

/// What a paste does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Paste {
    /// Send these bytes.
    Send(String),
    /// Show the warning with this preview first; "Paste" then sends [`paste_bytes`].
    Warn {
        /// Visible preview (control characters shown as `^X`, at most 5 lines).
        preview: String,
    },
}

/// Whether text needs the paste warning: a line break or another control character.
#[must_use]
pub fn is_risky(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// The bytes a paste sends: in bracketed mode wrapped in the paste markers (with any marker
/// inside the text removed, so it cannot end the paste early); otherwise line breaks become
/// carriage returns, as typed.
#[must_use]
pub fn paste_bytes(text: &str, bracketed: bool) -> String {
    if bracketed {
        format!(
            "{BRACKET_START}{}{BRACKET_END}",
            text.replace(BRACKET_END, "").replace(BRACKET_START, "")
        )
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r")
    }
}

/// Decides a paste. `bracketed` is whether the remote program enabled bracketed paste.
#[must_use]
pub fn paste(text: &str, bracketed: bool, warning: PasteWarning) -> Paste {
    if bracketed || warning == PasteWarning::Off || !is_risky(text) {
        Paste::Send(paste_bytes(text, bracketed))
    } else {
        Paste::Warn {
            preview: preview(text),
        }
    }
}

/// A visible preview: control characters other than line breaks shown as `^X`, at most 5
/// lines of 200 characters, `…` when cut.
#[must_use]
pub fn preview(text: &str) -> String {
    let mut lines: Vec<String> = text
        .split('\n')
        .take(6)
        .map(|line| {
            let shown: String = line
                .trim_end_matches('\r')
                .chars()
                .flat_map(|c| match c {
                    '\u{7f}' => vec!['^', '?'],
                    c if c.is_control() => vec![
                        '^',
                        char::from(u8::try_from(u32::from(c) + 64).unwrap_or(b'?')),
                    ],
                    c => vec![c],
                })
                .collect();
            if shown.chars().count() > 200 {
                shown.chars().take(200).chain(['…']).collect()
            } else {
                shown
            }
        })
        .collect();
    if lines.len() > 5 {
        lines.truncate(5);
        lines.push("…".into());
    }
    lines.join("\n")
}

/// The user's answer to the paste warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasteAnswer {
    /// Paste this time.
    Paste,
    /// Do not paste.
    Cancel,
    /// Paste, and do not warn again for this host.
    DontAskAgain,
}

impl PasteAnswer {
    /// Whether to paste, and the host choice to store (if it changes).
    #[must_use]
    pub fn apply(self) -> (bool, Option<PasteWarning>) {
        match self {
            Self::Paste => (true, None),
            Self::Cancel => (false, None),
            Self::DontAskAgain => (true, Some(PasteWarning::Off)),
        }
    }
}

/// A hyperlink the user asked to open (Mod+click): the full target to show in the
/// confirmation, control characters removed. `None` for an empty target.
#[must_use]
pub fn hyperlink_target(uri: &str) -> Option<String> {
    let clean: String = uri.chars().filter(|c| !c.is_control()).collect();
    (!clean.trim().is_empty()).then_some(clean)
}

/// Whether a hyperlink may be opened at all, after the user confirmed it: only `http` and
/// `https`. `file:`, `ssh:`, `rooty:` and any custom scheme are shown but never opened, since
/// they could start another program or read a local file on the strength of terminal output.
#[must_use]
pub fn hyperlink_openable(uri: &str) -> bool {
    let Some(clean) = hyperlink_target(uri) else {
        return false;
    };
    let Some((scheme, rest)) = clean.trim().split_once("://") else {
        return false;
    };
    matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
        && !rest.is_empty()
        && !rest.starts_with('/')
}
