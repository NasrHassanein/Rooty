//! Splits a config file into lines without losing a byte, and splits directive arguments the
//! way OpenSSH does (`argv_split` in `misc.c`).

/// The line terminator of one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Last line without a terminator.
    None,
    /// `\n`.
    Lf,
    /// `\r\n`.
    CrLf,
}

impl Ending {
    /// The terminator's bytes.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// UTF-8 byte-order mark.
pub const BOM: &str = "\u{feff}";

/// Splits `text` (BOM already removed) into `(line text, ending)` pairs. Joining every text
/// with its ending gives `text` back.
#[must_use]
pub fn split_lines(text: &str) -> Vec<(&str, Ending)> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(i) = rest.find('\n') {
            let (line, ending) = match rest[..i].strip_suffix('\r') {
                Some(l) => (l, Ending::CrLf),
                None => (&rest[..i], Ending::Lf),
            };
            out.push((line, ending));
            rest = &rest[i + 1..];
        } else {
            out.push((rest, Ending::None));
            rest = "";
        }
    }
    out
}

/// Why an argument list could not be split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitError {
    /// A quote was opened and never closed.
    UnterminatedQuote,
}

/// Splits arguments: whitespace separates them, `"` and `'` quote, a backslash escapes a
/// quote, a backslash, or (outside quotes) whitespace, and an unquoted `#` at the start of an
/// argument begins a comment that runs to the end of the line.
///
/// # Errors
/// An unterminated quote.
pub fn split_args(s: &str) -> Result<Vec<String>, SplitError> {
    let mut args = Vec::new();
    let mut chars = s.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        let Some(&first) = chars.peek() else { break };
        if first == '#' {
            break;
        }
        let mut arg = String::new();
        let mut quote: Option<char> = None;
        while let Some(c) = chars.next() {
            match (c, quote) {
                ('\\', q) => match chars.peek() {
                    Some(&n)
                        if n == '\\'
                            || n == '"'
                            || n == '\''
                            || (q.is_none() && n.is_whitespace()) =>
                    {
                        arg.push(n);
                        chars.next();
                    }
                    _ => arg.push('\\'),
                },
                ('"' | '\'', None) => quote = Some(c),
                (c, Some(q)) if c == q => quote = None,
                (c, None) if c.is_whitespace() => break,
                (c, _) => arg.push(c),
            }
        }
        if quote.is_some() {
            return Err(SplitError::UnterminatedQuote);
        }
        args.push(arg);
    }
    Ok(args)
}
