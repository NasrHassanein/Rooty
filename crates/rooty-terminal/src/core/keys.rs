//! Keys to the bytes a terminal program expects (xterm conventions). App shortcuts are
//! matched by the keymap first; whatever reaches the terminal is encoded here (keyboard
//! contract: plain Ctrl+key always goes to the terminal).

/// Modifier keys held.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "independent modifier keys")]
pub struct Mods {
    /// Control.
    pub ctrl: bool,
    /// Alt / Option.
    pub alt: bool,
    /// Shift.
    pub shift: bool,
    /// Cmd / Super / Windows key.
    pub platform: bool,
}

impl Mods {
    /// xterm modifier parameter: 1 + shift + 2·alt + 4·ctrl (1 = none).
    fn param(self) -> u8 {
        1 + u8::from(self.shift) + 2 * u8::from(self.alt) + 4 * u8::from(self.ctrl)
    }
}

/// Terminal state that changes key encoding.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyMode {
    /// Application cursor keys (DECCKM).
    pub app_cursor: bool,
    /// Alt sends ESC before the key (Linux, Windows; on macOS Option types characters).
    pub alt_is_meta: bool,
}

fn csi(final_byte: char, mods: Mods, app: bool) -> Vec<u8> {
    match mods.param() {
        1 if app => format!("\x1bO{final_byte}").into_bytes(),
        1 => format!("\x1b[{final_byte}").into_bytes(),
        m => format!("\x1b[1;{m}{final_byte}").into_bytes(),
    }
}

fn tilde(code: u8, mods: Mods) -> Vec<u8> {
    match mods.param() {
        1 => format!("\x1b[{code}~").into_bytes(),
        m => format!("\x1b[{code};{m}~").into_bytes(),
    }
}

fn ctrl_byte(c: char) -> Option<u8> {
    Some(match c.to_ascii_lowercase() {
        c @ 'a'..='z' => c as u8 & 0x1f,
        '@' | '2' | ' ' => 0,
        '[' | '3' => 0x1b,
        '\\' | '4' => 0x1c,
        ']' | '5' => 0x1d,
        '^' | '6' => 0x1e,
        '_' | '-' | '7' => 0x1f,
        '?' | '8' => 0x7f,
        _ => return None,
    })
}

fn with_meta(mut bytes: Vec<u8>, meta: bool) -> Vec<u8> {
    if meta {
        bytes.insert(0, 0x1b);
    }
    bytes
}

/// Encodes a key. `key` is the key name (`a`, `enter`, `up`, `f5`, …); `typed` the text it
/// produces with the current layout and Shift, if any. `None` means the terminal ignores it
/// (Cmd/Super combinations are left to the app).
#[must_use]
pub fn encode(key: &str, typed: Option<&str>, mods: Mods, state: KeyMode) -> Option<Vec<u8>> {
    if mods.platform {
        return None;
    }
    let meta = mods.alt && state.alt_is_meta;
    let named = match key {
        "enter" => Some(with_meta(b"\r".to_vec(), meta)),
        "backspace" if mods.ctrl => Some(with_meta(vec![0x08], meta)),
        "backspace" => Some(with_meta(vec![0x7f], meta)),
        "tab" if mods.shift => Some(b"\x1b[Z".to_vec()),
        "tab" => Some(with_meta(b"\t".to_vec(), meta)),
        "escape" => Some(with_meta(vec![0x1b], meta)),
        "space" if mods.ctrl => Some(with_meta(vec![0], meta)),
        "up" => Some(csi('A', mods, state.app_cursor)),
        "down" => Some(csi('B', mods, state.app_cursor)),
        "right" => Some(csi('C', mods, state.app_cursor)),
        "left" => Some(csi('D', mods, state.app_cursor)),
        "home" => Some(csi('H', mods, state.app_cursor)),
        "end" => Some(csi('F', mods, state.app_cursor)),
        "insert" => Some(tilde(2, mods)),
        "delete" => Some(tilde(3, mods)),
        "pageup" => Some(tilde(5, mods)),
        "pagedown" => Some(tilde(6, mods)),
        "f1" => Some(csi('P', mods, true)),
        "f2" => Some(csi('Q', mods, true)),
        "f3" => Some(csi('R', mods, true)),
        "f4" => Some(csi('S', mods, true)),
        "f5" => Some(tilde(15, mods)),
        "f6" => Some(tilde(17, mods)),
        "f7" => Some(tilde(18, mods)),
        "f8" => Some(tilde(19, mods)),
        "f9" => Some(tilde(20, mods)),
        "f10" => Some(tilde(21, mods)),
        "f11" => Some(tilde(23, mods)),
        "f12" => Some(tilde(24, mods)),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    if mods.ctrl {
        let mut chars = key.chars();
        if let (Some(c), None) = (chars.next(), chars.next())
            && let Some(b) = ctrl_byte(c)
        {
            return Some(with_meta(vec![b], meta));
        }
    }
    if meta {
        // Alt+key: ESC then the unshifted or shifted character.
        let text = typed.filter(|t| !t.is_empty()).unwrap_or(key);
        if text.chars().count() == 1 {
            return Some(with_meta(text.as_bytes().to_vec(), true));
        }
    }
    match typed {
        Some(t) if !t.is_empty() && !mods.ctrl => Some(t.as_bytes().to_vec()),
        _ if key == "space" => Some(b" ".to_vec()),
        _ => None,
    }
}
