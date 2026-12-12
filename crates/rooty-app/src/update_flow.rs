//! The updater's flow around the verification rules in [`crate::updater`]: check, download,
//! stage, apply on the next start (FR-028; contracts/update-manifest.md). Network access goes
//! through [`Transport`] so the flow can be tested without a server.

use std::io;
use std::path::{Path, PathBuf};

use crate::updater::{
    Keys, Offer, Reject, UpdaterState, Verified, Version, evaluate, verify_artifact,
};

/// Fetches bytes from a URL.
pub trait Transport {
    /// Returns the response body.
    ///
    /// # Errors
    ///
    /// The request failed or the server answered with an error.
    fn get(&self, url: &str) -> io::Result<Vec<u8>>;
}

/// HTTPS through `ureq`, sending only the contract's `User-Agent`.
pub struct Https {
    agent: ureq::Agent,
    user_agent: String,
}

impl Https {
    /// `Rooty/<version> (<os>; <arch>)`.
    #[must_use]
    pub fn new(version: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .https_only(true)
            .build();
        Self {
            agent: config.into(),
            user_agent: format!(
                "Rooty/{version} ({}; {})",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        }
    }
}

impl Transport for Https {
    fn get(&self, url: &str) -> io::Result<Vec<u8>> {
        let mut response = self
            .agent
            .get(url)
            .header("User-Agent", &self.user_agent)
            .call()
            .map_err(io::Error::other)?;
        response
            .body_mut()
            .with_config()
            .limit(512 * 1024 * 1024)
            .read_to_vec()
            .map_err(io::Error::other)
    }
}

/// Why a check or download produced nothing.
#[derive(Debug)]
pub enum Failure {
    /// The network failed; ignored apart from a log line.
    Network(io::Error),
    /// The manifest or download was refused.
    Rejected(Reject),
    /// Staging on disk failed.
    Disk(io::Error),
}

/// `<base>/manifest.json` and its signature, verified; `Ok(None)` when there is no newer
/// release.
///
/// # Errors
///
/// [`Failure`].
pub fn check(
    transport: &dyn Transport,
    base_url: &str,
    keys: &Keys,
    state: &UpdaterState,
    running: &str,
    platform: &str,
) -> Result<Option<Verified>, Failure> {
    let base = base_url.trim_end_matches('/');
    let manifest = transport
        .get(&format!("{base}/manifest.json"))
        .map_err(Failure::Network)?;
    let signature = transport
        .get(&format!("{base}/manifest.json.minisig"))
        .map_err(Failure::Network)?;
    let signature = String::from_utf8_lossy(&signature);
    match evaluate(&manifest, &signature, keys, state, running, platform) {
        Ok(v) => Ok(Some(v)),
        Err(Reject::NotNewer | Reject::Skipped) => Ok(None),
        Err(e) => Err(Failure::Rejected(e)),
    }
}

/// Where the staged download is kept.
#[must_use]
pub fn staged_path(data: &Path, version: Version) -> PathBuf {
    data.join("staged")
        .join(format!("{}.{}.{}", version.0, version.1, version.2))
        .join("Rooty")
}

/// Downloads the offer, verifies hash and signature, and writes it to the staging folder.
/// The state gets `staged_version`.
///
/// # Errors
///
/// [`Failure`]; nothing is left staged on failure.
pub fn download_and_stage(
    transport: &dyn Transport,
    offer: &Offer,
    keys: &Keys,
    state: &mut UpdaterState,
    data: &Path,
) -> Result<PathBuf, Failure> {
    let bytes = transport
        .get(&offer.artifact.url)
        .map_err(Failure::Network)?;
    verify_artifact(&bytes, offer, keys, state).map_err(Failure::Rejected)?;
    let target = staged_path(data, offer.version);
    let write = || -> io::Result<()> {
        let dir = target
            .parent()
            .ok_or_else(|| io::Error::other("no folder"))?;
        std::fs::create_dir_all(dir)?;
        let tmp = target.with_extension("part");
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &target)
    };
    write().map_err(Failure::Disk)?;
    let v = offer.version;
    state.staged_version = Some(format!("{}.{}.{}", v.0, v.1, v.2));
    Ok(target)
}

/// On the next start: swaps the staged file in, keeping the running one as the previous
/// version, and records it. Returns the version now installed, or `None` when nothing was
/// staged. Never closes anything; it only runs before the UI exists.
///
/// # Errors
///
/// The files could not be moved; the running file is left as it was.
pub fn apply_staged(
    state: &mut UpdaterState,
    data: &Path,
    installed: &Path,
    running: &str,
) -> io::Result<Option<String>> {
    let Some(staged) = state.staged_version.clone() else {
        return Ok(None);
    };
    let Some(parsed) = Version::parse(&staged) else {
        state.staged_version = None;
        return Ok(None);
    };
    let new_file = staged_path(data, parsed);
    if !new_file.is_file() {
        state.staged_version = None;
        return Ok(None);
    }
    let previous = crate::update_guard::previous_file(data, running);
    if let Some(dir) = previous.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::rename(installed, &previous)?;
    if let Err(e) = std::fs::copy(&new_file, installed) {
        let _ = std::fs::rename(&previous, installed);
        return Err(e);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(installed, std::fs::Permissions::from_mode(0o755))?;
    }
    let _ = std::fs::remove_dir_all(new_file.parent().unwrap_or(data));
    state.previous_version = Some(running.to_owned());
    state.staged_version = None;
    state.failed_starts = 0;
    Ok(Some(staged))
}
