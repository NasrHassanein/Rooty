//! One running Rooty per user session (FR-033; contracts/single-instance.md; ADR 0004).
//!
//! The first process takes an exclusive lock on `instance.lock`, writes `instance.json` and
//! listens on a local socket (named pipe on Windows). A second launch reads only
//! `instance.json`, then either refuses (another OS session), forwards its request and exits,
//! or reports that the running instance is not responding after [`REPLY_TIMEOUT`].

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};
use serde::{Deserialize, Serialize};

/// Lock file name (state folder).
pub const LOCK_FILE: &str = "instance.lock";
/// Instance description file name (state folder).
pub const INFO_FILE: &str = "instance.json";
/// Socket file name (runtime folder; Unix only).
pub const SOCKET_FILE: &str = "instance.sock";
/// How long a second launch waits for the running instance.
pub const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// Largest request line accepted.
pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
/// Most hosts in one request.
pub const MAX_HOSTS: usize = 50;

/// Where a launch request came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Command-line arguments: connect without confirmation.
    Cli,
    /// A `rooty://` link: always confirm (FR-033a).
    Link,
    /// Plain launch.
    None,
}

/// What a launch asks the running instance to do (data-model.md `InstanceRequest.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Bring the window forward, then open `hosts`.
    Activate,
}

/// A validated launch request (data-model.md `InstanceRequest.kind`, `InstanceRequest.hosts`,
/// `InstanceRequest.source`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// Protocol version, always 1.
    pub v: u32,
    /// Always `activate`.
    pub kind: Kind,
    /// Where it came from.
    pub source: Source,
    /// Host aliases to open.
    pub hosts: Vec<String>,
}

impl Request {
    /// An `activate` request.
    #[must_use]
    pub fn activate(source: Source, hosts: Vec<String>) -> Self {
        Self {
            v: 1,
            kind: Kind::Activate,
            source,
            hosts,
        }
    }

    /// Checks the contract's rules.
    ///
    /// # Errors
    /// A description of the first broken rule.
    pub fn validate(&self) -> Result<(), String> {
        if self.v != 1 {
            return Err(format!("unsupported version {}", self.v));
        }
        if self.hosts.len() > MAX_HOSTS {
            return Err(format!(
                "{} hosts, at most {MAX_HOSTS} allowed",
                self.hosts.len()
            ));
        }
        if self.source == Source::Link && self.hosts.len() != 1 {
            return Err("a link names exactly one host".into());
        }
        for h in &self.hosts {
            let chars = h.chars().count();
            if chars == 0 || chars > 255 {
                return Err("a host alias must be 1 to 255 characters".into());
            }
            if h.chars().any(char::is_control) {
                return Err("a host alias must not contain control characters".into());
            }
        }
        Ok(())
    }

    /// Parses and validates one request line.
    ///
    /// # Errors
    /// The line is too long, not valid JSON for a request, or breaks a rule.
    pub fn parse(line: &str) -> Result<Self, String> {
        if line.len() > MAX_REQUEST_BYTES {
            return Err("request too long".into());
        }
        let req: Self = serde_json::from_str(line).map_err(|e| format!("invalid request: {e}"))?;
        req.validate()?;
        Ok(req)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Reply {
    v: u32,
    ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Contents of `instance.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstanceInfo {
    /// Always 1.
    pub schema_version: u32,
    /// Process ID of the running instance.
    pub pid: u32,
    /// Its OS session, or `None` if unknown.
    pub os_session: Option<String>,
    /// Socket path or pipe name.
    pub endpoint: String,
}

/// Folders and identity used by [`start`].
#[derive(Debug, Clone)]
pub struct Setup {
    /// State folder (lock and `instance.json`).
    pub state_dir: PathBuf,
    /// Short per-user folder for the socket (Unix).
    pub runtime_dir: PathBuf,
    /// This process's OS session.
    pub os_session: Option<String>,
    /// Pipe name suffix on Windows (normally the user name).
    pub user: String,
}

/// Outcome of [`start`].
#[derive(Debug)]
pub enum Startup {
    /// This is the running instance; keep the value alive for the life of the app.
    Primary(Primary),
    /// The request was handed to the running instance; exit 0.
    Forwarded,
    /// Rooty runs in another session of this account; tell the user, exit 0.
    OtherSession,
    /// Rooty seems to run but did not answer; tell the user, exit 1.
    NotResponding(String),
}

/// The running instance: holds the lock and receives requests from later launches.
#[derive(Debug)]
pub struct Primary {
    lock: InstanceLock,
    requests: mpsc::Receiver<Request>,
}

/// Holds the instance lock; dropping it gives up the single-instance role.
#[derive(Debug)]
pub struct InstanceLock(#[allow(dead_code)] File);

impl Primary {
    /// The channel of validated requests from later launches.
    #[must_use]
    pub fn requests(&self) -> &mpsc::Receiver<Request> {
        &self.requests
    }

    /// Splits into the lock (keep it for the life of the app) and the request channel, so
    /// the channel can move to the thread that waits on it.
    #[must_use]
    pub fn into_parts(self) -> (InstanceLock, mpsc::Receiver<Request>) {
        (self.lock, self.requests)
    }
}

/// Takes the single-instance role or hands `request` to the running instance.
///
/// # Errors
/// The state or runtime folder cannot be created, or the socket cannot be opened.
pub fn start(setup: &Setup, request: &Request) -> std::io::Result<Startup> {
    fs::create_dir_all(&setup.state_dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(setup.state_dir.join(LOCK_FILE))?;
    match lock.try_lock() {
        Ok(()) => become_primary(setup, lock).map(Startup::Primary),
        Err(fs::TryLockError::WouldBlock) => Ok(forward(setup, request)),
        Err(fs::TryLockError::Error(e)) => Err(e),
    }
}

fn endpoint(setup: &Setup) -> String {
    if cfg!(windows) {
        let user: String = setup
            .user
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        format!("rooty-{user}-instance")
    } else {
        setup
            .runtime_dir
            .join(SOCKET_FILE)
            .to_string_lossy()
            .into_owned()
    }
}

fn socket_name(endpoint: &str) -> std::io::Result<Name<'static>> {
    #[cfg(windows)]
    {
        use interprocess::local_socket::GenericNamespaced;
        endpoint.to_owned().to_ns_name::<GenericNamespaced>()
    }
    #[cfg(not(windows))]
    {
        use interprocess::local_socket::GenericFilePath;
        PathBuf::from(endpoint)
            .to_fs_name::<GenericFilePath>()
            .map(Name::into_owned)
    }
}

fn become_primary(setup: &Setup, lock: File) -> std::io::Result<Primary> {
    let endpoint = endpoint(setup);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::create_dir_all(&setup.runtime_dir)?;
        fs::set_permissions(&setup.runtime_dir, fs::Permissions::from_mode(0o700))?;
    }
    // We hold the lock, so a socket file left by a crash is stale and can be replaced.
    let listener = ListenerOptions::new()
        .name(socket_name(&endpoint)?)
        .try_overwrite(true)
        .create_sync()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&endpoint, fs::Permissions::from_mode(0o600))?;
    }
    let info = InstanceInfo {
        schema_version: 1,
        pid: std::process::id(),
        os_session: setup.os_session.clone(),
        endpoint,
    };
    let json = serde_json::to_vec(&info).map_err(std::io::Error::other)?;
    rooty_fsutil::write_atomic(&setup.state_dir.join(INFO_FILE), &json)
        .map_err(std::io::Error::other)?;

    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("rooty-instance".into())
        .spawn(move || {
            for conn in listener.incoming() {
                let Ok(conn) = conn else { continue };
                let tx = tx.clone();
                // One thread per connection, so a silent client cannot block the next launch.
                let _ = std::thread::Builder::new()
                    .name("rooty-instance-conn".into())
                    .spawn(move || serve(conn, &tx));
            }
        })?;
    Ok(Primary {
        lock: InstanceLock(lock),
        requests: rx,
    })
}

fn serve(conn: Stream, tx: &mpsc::Sender<Request>) {
    let mut reader = BufReader::new(conn);
    let mut line = String::new();
    let limit = u64::try_from(MAX_REQUEST_BYTES + 1).unwrap_or(u64::MAX);
    let read = reader.by_ref().take(limit).read_line(&mut line);
    let reply = match read
        .map_err(|e| e.to_string())
        .and_then(|_| Request::parse(line.trim_end()))
    {
        Ok(req) => {
            let delivered = tx.send(req).is_ok();
            Reply {
                v: 1,
                ok: delivered,
                error: (!delivered).then(|| "shutting down".into()),
            }
        }
        Err(e) => Reply {
            v: 1,
            ok: false,
            error: Some(e),
        },
    };
    if let Ok(mut text) = serde_json::to_string(&reply) {
        text.push('\n');
        let _ = reader.get_mut().write_all(text.as_bytes());
        let _ = reader.get_mut().flush();
    }
}

/// Second launch: reads only `instance.json`, then refuses, forwards, or times out.
fn forward(setup: &Setup, request: &Request) -> Startup {
    let deadline = Instant::now() + REPLY_TIMEOUT;
    // The running instance writes instance.json right after taking the lock; wait briefly.
    let info = loop {
        match read_info(&setup.state_dir) {
            Some(info) => break info,
            None if Instant::now() >= deadline => {
                return Startup::NotResponding("instance.json is missing or invalid".into());
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    if !crate::os_session::same(info.os_session.as_deref(), setup.os_session.as_deref()) {
        return Startup::OtherSession;
    }
    let (tx, rx) = mpsc::channel();
    let line = match serde_json::to_string(request) {
        Ok(mut l) => {
            l.push('\n');
            l
        }
        Err(e) => return Startup::NotResponding(e.to_string()),
    };
    // Connecting and reading can block; a helper thread lets us give up after the timeout.
    let _ = std::thread::Builder::new()
        .name("rooty-forward".into())
        .spawn(move || {
            let _ = tx.send(send(&info.endpoint, &line));
        });
    let left = deadline.saturating_duration_since(Instant::now());
    match rx.recv_timeout(left) {
        Ok(Ok(reply)) if reply.ok => Startup::Forwarded,
        Ok(Ok(reply)) => Startup::NotResponding(reply.error.unwrap_or_default()),
        Ok(Err(e)) => Startup::NotResponding(e.to_string()),
        Err(_) => Startup::NotResponding("no reply within 5 seconds".into()),
    }
}

fn read_info(state_dir: &Path) -> Option<InstanceInfo> {
    let text = fs::read(state_dir.join(INFO_FILE)).ok()?;
    serde_json::from_slice::<InstanceInfo>(&text)
        .ok()
        .filter(|i| i.schema_version == 1)
}

fn send(endpoint: &str, line: &str) -> std::io::Result<Reply> {
    let mut conn = BufReader::new(Stream::connect(socket_name(endpoint)?)?);
    conn.get_mut().write_all(line.as_bytes())?;
    conn.get_mut().flush()?;
    let mut answer = String::new();
    conn.read_line(&mut answer)?;
    serde_json::from_str(answer.trim_end()).map_err(std::io::Error::other)
}
