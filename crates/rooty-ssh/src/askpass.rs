//! Askpass helper mode (contracts/askpass-helper.md; FR-017, FR-017f; research R8, R29, R32).
//!
//! Interactive sessions run `ssh` with `SSH_ASKPASS` pointing at Rooty and a per-session token
//! and socket. `ssh` then runs `rooty "<prompt>"`; in that mode Rooty starts no UI, sends the
//! token and prompt to the running instance over the socket, and prints the answer. The
//! running instance answers from saved credentials (one store attempt per connection
//! attempt) or its own secret prompt, and refuses anything else (host-key questions, one-time
//! codes) so `ssh` falls back to its terminal prompt. Probes never get these variables.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use interprocess::local_socket::{ListenerOptions, Name, Stream, prelude::*};
use serde::{Deserialize, Serialize};

use crate::keyring::{Account, Credentials, Secret, SecretStore, classify_prompt};

/// Env var holding the per-session token; its presence selects helper mode.
pub const TOKEN_ENV: &str = "ROOTY_ASKPASS_TOKEN";
/// Env var holding the per-session socket.
pub const SOCKET_ENV: &str = "ROOTY_ASKPASS_SOCKET";
/// Largest request accepted.
pub const MAX_REQUEST_BYTES: usize = 8 * 1024;
/// Flatpak wrapper script name, under the app's data folder.
pub const FLATPAK_WRAPPER: &str = "askpass.sh";
/// Content of the Flatpak wrapper (host `ssh` cannot run `/app/bin/rooty`).
pub const FLATPAK_WRAPPER_SCRIPT: &str =
    "#!/bin/sh\nexec flatpak run --command=rooty dev.rooty.Rooty \"$@\"\n";

/// A per-session one-time token: 256 random bits, hex.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Token(String);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(…)")
    }
}

impl Token {
    /// A fresh token.
    ///
    /// # Errors
    /// The OS random source failed.
    pub fn generate() -> std::io::Result<Self> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok(Self(bytes.iter().fold(
            String::with_capacity(64),
            |mut s, b| {
                use std::fmt::Write as _;
                let _ = write!(s, "{b:02x}");
                s
            },
        )))
    }

    /// The hex text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What the helper sends.
#[derive(Debug, Serialize, Deserialize)]
pub struct Request {
    /// Protocol version, 1.
    pub v: u32,
    /// The session token.
    pub token: String,
    /// The prompt `ssh` passed.
    pub prompt: String,
}

/// What the instance answers.
#[derive(Serialize, Deserialize)]
pub struct Reply {
    /// Protocol version, 1.
    pub v: u32,
    /// The secret, or `None` to refuse (the helper exits 1).
    pub secret: Option<Secret>,
}

/// Whether this process was started by `ssh` as askpass (checked before single-instance).
#[must_use]
pub fn is_helper(env: &dyn Fn(&str) -> Option<String>) -> bool {
    env(TOKEN_ENV).is_some_and(|t| !t.is_empty())
}

/// Helper mode: asks the running instance and prints the secret. Returns the exit code.
/// `out` receives the secret line.
pub fn run_helper(prompt: &str, env: &dyn Fn(&str) -> Option<String>, out: &mut dyn Write) -> i32 {
    let (Some(token), Some(socket)) = (env(TOKEN_ENV), env(SOCKET_ENV)) else {
        return 1;
    };
    let req = Request {
        v: 1,
        token,
        prompt: prompt.to_owned(),
    };
    match ask(&socket, &req) {
        Ok(Some(secret)) => {
            let ok = out
                .write_all(secret.as_bytes())
                .and_then(|()| out.write_all(b"\n"))
                .and_then(|()| out.flush())
                .is_ok();
            i32::from(!ok)
        }
        _ => 1,
    }
}

fn ask(endpoint: &str, req: &Request) -> std::io::Result<Option<Secret>> {
    let mut conn = BufReader::new(Stream::connect(socket_name(endpoint)?)?);
    let mut line = serde_json::to_string(req).map_err(std::io::Error::other)?;
    line.push('\n');
    conn.get_mut().write_all(line.as_bytes())?;
    conn.get_mut().flush()?;
    let mut answer = Secret::default();
    conn.read_line(&mut answer)?;
    let reply: Reply = serde_json::from_str(answer.trim_end()).map_err(std::io::Error::other)?;
    Ok(reply.secret.filter(|_| reply.v == 1))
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

/// The UI's own secret prompt: returns what the user typed, `None` if cancelled.
pub trait SecretPrompt: Send + Sync {
    /// Asks for the secret of `account` for a session of `host`, showing `prompt`.
    fn ask(&self, host: &str, account: &Account, prompt: &str) -> Option<Secret>;
}

#[derive(Default)]
struct SessionState {
    host: String,
    /// Accounts already looked up in the store during this connection attempt.
    store_tried: Vec<Account>,
    /// The last secret the user typed (offered for saving once connected).
    typed: Option<(Account, Secret)>,
    /// When the last prompt was answered.
    answered_at: Option<std::time::Instant>,
}

/// The instance side: tokens of connecting sessions and how prompts are answered.
pub struct Broker {
    sessions: Mutex<HashMap<Token, SessionState>>,
    credentials: Arc<Mutex<Credentials>>,
    store: Arc<dyn SecretStore + Send + Sync>,
    prompt: Arc<dyn SecretPrompt>,
}

impl Broker {
    /// A broker using these saved credentials, store and prompt.
    #[must_use]
    pub fn new(
        credentials: Arc<Mutex<Credentials>>,
        store: Arc<dyn SecretStore + Send + Sync>,
        prompt: Arc<dyn SecretPrompt>,
    ) -> Self {
        Self {
            sessions: Mutex::default(),
            credentials,
            store,
            prompt,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Token, SessionState>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A token for a session of `host` that is about to connect.
    ///
    /// # Errors
    /// No random source.
    pub fn register(&self, host: &str) -> std::io::Result<Token> {
        let token = Token::generate()?;
        self.lock().insert(
            token.clone(),
            SessionState {
                host: host.to_owned(),
                ..SessionState::default()
            },
        );
        Ok(token)
    }

    /// Ends the token (the session connected or ended) and returns the secret typed during
    /// it, for the "Save in system keychain?" offer (only if the session connected).
    pub fn revoke(&self, token: &Token) -> Option<(Account, Secret)> {
        self.lock().remove(token).and_then(|s| s.typed)
    }

    /// The secret typed for this session if it was answered at least `settled` ago (no new
    /// prompt since): the login worked, so it can be offered for saving. Taken only once.
    pub fn take_settled(
        &self,
        token: &Token,
        settled: std::time::Duration,
    ) -> Option<(Account, Secret)> {
        let mut sessions = self.lock();
        let s = sessions.get_mut(token)?;
        if s.answered_at.is_some_and(|t| t.elapsed() >= settled) {
            s.answered_at = None;
            return s.typed.take();
        }
        None
    }

    /// Whether a typed secret is waiting to settle.
    #[must_use]
    pub fn has_typed(&self, token: &Token) -> bool {
        self.lock().get(token).is_some_and(|s| s.typed.is_some())
    }

    /// A new connection attempt of the same session (reconnect): store lookups allowed again.
    pub fn new_attempt(&self, token: &Token) {
        if let Some(s) = self.lock().get_mut(token) {
            s.store_tried.clear();
            s.typed = None;
            s.answered_at = None;
        }
    }

    /// Answers one helper request; `None` refuses.
    #[must_use]
    pub fn answer(&self, req: &Request) -> Option<Secret> {
        if req.v != 1 {
            return None;
        }
        let token = Token(req.token.clone());
        let (host, first_try) = {
            let mut sessions = self.lock();
            let s = sessions.get_mut(&token)?;
            let account = classify_prompt(&req.prompt, &s.host)?;
            let first = !s.store_tried.contains(&account);
            if first {
                s.store_tried.push(account);
            }
            (s.host.clone(), first)
        };
        let account = classify_prompt(&req.prompt, &host)?;
        // The store is asked once per account and attempt: a wrong saved secret makes `ssh`
        // ask again, and then the user is asked instead of looping on the same answer.
        if first_try {
            let saved = self
                .credentials
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .lookup(&*self.store, &account);
            if saved.is_some() {
                return saved;
            }
        }
        let typed = self.prompt.ask(&host, &account, &req.prompt)?;
        // `None` if the token was revoked while the dialog was open.
        let mut sessions = self.lock();
        let s = sessions.get_mut(&token)?;
        s.typed = Some((account, typed.clone()));
        s.answered_at = Some(std::time::Instant::now());
        Some(typed)
    }
}

/// A listening socket for one session; dropped (or [`Listener::close`]d) when the session
/// connects or ends.
pub struct Listener {
    endpoint: String,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

impl Listener {
    /// The endpoint for `ROOTY_ASKPASS_SOCKET`.
    #[must_use]
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Stops listening and removes the socket file.
    pub fn close(&self) {
        if !self.stop.swap(true, std::sync::atomic::Ordering::SeqCst) {
            // Wake the accept loop so it sees the flag.
            let _ =
                Stream::connect(socket_name(&self.endpoint).unwrap_or_else(|_| unreachable_name()));
            #[cfg(unix)]
            let _ = std::fs::remove_file(&self.endpoint);
        }
    }
}

fn unreachable_name() -> Name<'static> {
    #[cfg(windows)]
    {
        use interprocess::local_socket::GenericNamespaced;
        "rooty-askpass-none"
            .to_ns_name::<GenericNamespaced>()
            .unwrap_or_else(|_| unreachable!())
    }
    #[cfg(not(windows))]
    {
        use interprocess::local_socket::GenericFilePath;
        "/nonexistent/rooty-askpass"
            .to_fs_name::<GenericFilePath>()
            .unwrap_or_else(|_| unreachable!())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.close();
    }
}

/// The endpoint for a token: a socket file in `dir` (mode 0600, folder 0700) on Unix, a
/// namespaced pipe on Windows. Named after part of the token so sessions never share one.
#[must_use]
pub fn endpoint_for(dir: &Path, token: &Token) -> String {
    let id = &token.as_str()[..16];
    if cfg!(windows) {
        format!("rooty-askpass-{id}")
    } else {
        dir.join(format!("askpass-{id}.sock"))
            .to_string_lossy()
            .into_owned()
    }
}

/// Starts listening for one session's helper requests.
///
/// # Errors
/// The socket could not be created.
pub fn listen(broker: Arc<Broker>, dir: &Path, token: &Token) -> std::io::Result<Listener> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir_all(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    let endpoint = endpoint_for(dir, token);
    let listener = ListenerOptions::new()
        .name(socket_name(&endpoint)?)
        .try_overwrite(true)
        .create_sync()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&endpoint, std::fs::Permissions::from_mode(0o600))?;
    }
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    std::thread::Builder::new()
        .name("rooty-askpass".into())
        .spawn(move || {
            for conn in listener.incoming() {
                if flag.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                let Ok(conn) = conn else { continue };
                let broker = Arc::clone(&broker);
                // The user's prompt may take a while: one thread per request.
                let _ = std::thread::Builder::new()
                    .name("rooty-askpass-conn".into())
                    .spawn(move || serve(conn, &broker));
            }
        })?;
    Ok(Listener { endpoint, stop })
}

fn serve(conn: Stream, broker: &Broker) {
    let mut reader = BufReader::new(conn);
    let mut line = String::new();
    let limit = u64::try_from(MAX_REQUEST_BYTES + 1).unwrap_or(u64::MAX);
    let secret = reader
        .by_ref()
        .take(limit)
        .read_line(&mut line)
        .ok()
        .filter(|n| *n <= MAX_REQUEST_BYTES)
        .and_then(|_| serde_json::from_str::<Request>(line.trim_end()).ok())
        .and_then(|req| broker.answer(&req));
    if let Ok(text) = serde_json::to_string(&Reply { v: 1, secret }) {
        // The reply text contains the secret, so it is wiped too.
        let mut text = Secret::new(text);
        text.push('\n');
        let _ = reader.get_mut().write_all(text.as_bytes());
        let _ = reader.get_mut().flush();
    }
}

/// Environment for an interactive session. `askpass` is the Rooty executable (or the
/// Flatpak wrapper). `display_set` says whether `DISPLAY` is already set (Linux needs one).
#[must_use]
pub fn session_env(
    askpass: &Path,
    token: &Token,
    endpoint: &str,
    display_set: bool,
) -> Vec<(String, String)> {
    let mut env = vec![
        (
            "SSH_ASKPASS".to_owned(),
            askpass.to_string_lossy().into_owned(),
        ),
        ("SSH_ASKPASS_REQUIRE".to_owned(), "prefer".to_owned()),
        (TOKEN_ENV.to_owned(), token.as_str().to_owned()),
        (SOCKET_ENV.to_owned(), endpoint.to_owned()),
    ];
    if cfg!(target_os = "linux") && !display_set {
        env.push(("DISPLAY".to_owned(), ":0".to_owned()));
    }
    env
}

/// Writes the Flatpak wrapper script (mode 0700) into `data_dir` and returns its path.
///
/// # Errors
/// The file could not be written.
pub fn write_flatpak_wrapper(data_dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(data_dir)?;
    let path = data_dir.join(FLATPAK_WRAPPER);
    std::fs::write(&path, FLATPAK_WRAPPER_SCRIPT)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(path)
}
