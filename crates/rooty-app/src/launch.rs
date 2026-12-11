//! Launch requests (FR-033, FR-033a; contracts/single-instance.md): host aliases from the
//! command line (`rooty web1 db`, `rooty --open web1`) connect at once; a `rooty://open/<alias>`
//! link is untrusted input and always asks first. Only concrete hosts in the current config
//! are accepted; anything else produces a notice and no connection.

use crate::single_instance::{MAX_HOSTS, Request, Source};

/// Why a link was rejected (for the log; the notice is the same for all).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRejected {
    /// Not a URL, or not the `rooty` scheme.
    NotARootyLink,
    /// Not `rooty://open/<alias>` exactly: other host, extra path, query, fragment, user
    /// info or port, an empty or undecodable alias.
    BadForm,
    /// More than one link at once.
    SeveralLinks,
}

/// A parsed launch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// What to forward or handle.
    pub request: Request,
    /// Set when a link was given but rejected.
    pub rejected_link: Option<LinkRejected>,
}

/// Parses `rooty://open/<alias>`; returns the percent-decoded alias.
///
/// # Errors
/// [`LinkRejected`] for anything but that exact form.
pub fn parse_link(text: &str) -> Result<String, LinkRejected> {
    let url = url::Url::parse(text).map_err(|_| LinkRejected::NotARootyLink)?;
    if url.scheme() != "rooty" {
        return Err(LinkRejected::NotARootyLink);
    }
    let plain = url.host_str() == Some("open")
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    if !plain {
        return Err(LinkRejected::BadForm);
    }
    let path = url.path().strip_prefix('/').ok_or(LinkRejected::BadForm)?;
    if path.is_empty() || path.contains('/') {
        return Err(LinkRejected::BadForm);
    }
    let alias = percent_decode(path).ok_or(LinkRejected::BadForm)?;
    let ok = !alias.is_empty()
        && alias.chars().count() <= 255
        && !alias.chars().any(|c| c.is_control() || c == '/');
    if ok {
        Ok(alias)
    } else {
        Err(LinkRejected::BadForm)
    }
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn is_link(arg: &str) -> bool {
    arg.get(..6)
        .is_some_and(|p| p.eq_ignore_ascii_case("rooty:"))
}

/// Parses the arguments (without the program name). Options (starting with `-`, including
/// `--open`) are skipped; a `rooty:` argument is a link and the request is that link alone;
/// other arguments are aliases, at most [`MAX_HOSTS`].
#[must_use]
pub fn parse_args(args: &[String]) -> Launch {
    let links: Vec<&String> = args.iter().filter(|a| is_link(a)).collect();
    if !links.is_empty() {
        let parsed = if links.len() > 1 {
            Err(LinkRejected::SeveralLinks)
        } else {
            parse_link(links[0])
        };
        return match parsed {
            Ok(alias) => Launch {
                request: Request::activate(Source::Link, vec![alias]),
                rejected_link: None,
            },
            // The request format cannot carry a rejection: the running instance is only
            // brought forward and the rejection is logged.
            Err(why) => Launch {
                request: Request::activate(Source::None, Vec::new()),
                rejected_link: Some(why),
            },
        };
    }
    let hosts: Vec<String> = args
        .iter()
        .filter(|a| !a.starts_with('-'))
        .filter(|a| {
            let n = a.chars().count();
            n > 0 && n <= 255 && !a.chars().any(char::is_control)
        })
        .take(MAX_HOSTS)
        .cloned()
        .collect();
    let source = if hosts.is_empty() {
        Source::None
    } else {
        Source::Cli
    };
    Launch {
        request: Request::activate(source, hosts),
        rejected_link: None,
    }
}

/// What to do for one requested host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Open a tab and connect (command line).
    Connect(String),
    /// Ask "Connect to alias (hostname)?" first (link; no "don't ask again").
    Confirm {
        /// The alias.
        alias: String,
        /// Its effective host name.
        hostname: String,
    },
}

/// How a request is handled in the running instance.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Handling {
    /// Actions in request order.
    pub actions: Vec<Action>,
    /// Requested aliases that are not concrete hosts in the config (one notice lists them).
    pub unknown: Vec<String>,
}

/// Decides what to do. `hostname(alias)` gives the effective host name of a concrete host in
/// the current config, or `None`.
#[must_use]
pub fn handle(request: &Request, hostname: impl Fn(&str) -> Option<String>) -> Handling {
    let mut out = Handling::default();
    for alias in &request.hosts {
        match (hostname(alias), request.source) {
            (None, _) => out.unknown.push(alias.clone()),
            (Some(hostname), Source::Link) => out.actions.push(Action::Confirm {
                alias: alias.clone(),
                hostname,
            }),
            (Some(_), _) => out.actions.push(Action::Connect(alias.clone())),
        }
    }
    out
}
