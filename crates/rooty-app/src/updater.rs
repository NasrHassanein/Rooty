//! Update checks without the network (FR-028, FR-028c, FR-028d; contracts/update-manifest.md):
//! what a manifest must prove before anything is offered, key rotation, the "reinstall"
//! notice, and checking a downloaded artifact. Fetching, staging and applying use these rules.

use minisign_verify::{PublicKey, Signature};
use sha2::{Digest, Sha256};
use toml::{Table, Value};

/// File name in the data folder.
pub const STATE_FILE: &str = "updater.toml";
/// Supported `schema_version` of the state file.
pub const STATE_SCHEMA: u32 = 1;
/// Supported manifest `schema_version`.
pub const MANIFEST_SCHEMA: i64 = 1;

/// The two public keys built into this version (base64, as in a `.pub` file's second line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keys {
    /// Signs releases.
    pub current: String,
    /// Kept offline; signs key rotations only.
    pub backup: String,
}

/// A release number, `major.minor.patch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u64, pub u64, pub u64);

impl Version {
    /// Parses `1.2.3`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().split('.').map(str::parse::<u64>);
        let v = Self(
            parts.next()?.ok()?,
            parts.next()?.ok()?,
            parts.next()?.ok()?,
        );
        parts.next().is_none().then_some(v)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// A "reinstall required" notice: shown, never acted on (FR-028d).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReinstallNotice {
    /// Fluent id of the text.
    pub message_id: String,
    /// Where to download the new installer.
    pub download_url: String,
}

/// The updater's saved state (data-model.md `UpdaterState`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdaterState {
    /// A key accepted through rotation; replaces the built-in current key.
    pub current_key: Option<String>,
    /// Key ids that are never accepted again (lower-case hex).
    pub revoked_keys: Vec<String>,
    /// The highest rotation accepted.
    pub rotation_sequence: u64,
    /// A downloaded version waiting for the next start.
    pub staged_version: Option<String>,
    /// The version to go back to until the new one has started successfully.
    pub previous_version: Option<String>,
    /// Starts since the last success, 0–2.
    pub failed_starts: u8,
    /// Releases that failed to start; not offered again.
    pub skipped_versions: Vec<String>,
    /// A verified request to reinstall.
    pub reinstall_notice: Option<ReinstallNotice>,
}

fn strings(t: &Table, key: &str) -> Vec<String> {
    t.get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

impl UpdaterState {
    /// Reads a loaded table (without `schema_version`); bad values fall back to the default.
    #[must_use]
    pub fn from_table(t: &Table) -> Self {
        let text = |k: &str| t.get(k).and_then(Value::as_str).map(str::to_owned);
        let notice = t
            .get("reinstall_notice")
            .and_then(Value::as_table)
            .and_then(|n| {
                Some(ReinstallNotice {
                    message_id: n.get("message_id")?.as_str()?.to_owned(),
                    download_url: n.get("download_url")?.as_str()?.to_owned(),
                })
            });
        Self {
            current_key: text("current_key"),
            revoked_keys: strings(t, "revoked_keys"),
            rotation_sequence: t
                .get("rotation_sequence")
                .and_then(Value::as_integer)
                .and_then(|n| u64::try_from(n).ok())
                .unwrap_or(0),
            staged_version: text("staged_version"),
            previous_version: text("previous_version"),
            failed_starts: t
                .get("failed_starts")
                .and_then(Value::as_integer)
                .and_then(|n| u8::try_from(n).ok())
                .map_or(0, |n| n.min(2)),
            skipped_versions: strings(t, "skipped_versions"),
            reinstall_notice: notice,
        }
    }

    /// The table to save (without `schema_version`).
    #[must_use]
    pub fn to_table(&self) -> Table {
        let mut t = Table::new();
        let array = |v: &[String]| Value::Array(v.iter().cloned().map(Value::String).collect());
        if let Some(k) = &self.current_key {
            t.insert("current_key".into(), k.clone().into());
        }
        t.insert("revoked_keys".into(), array(&self.revoked_keys));
        t.insert(
            "rotation_sequence".into(),
            i64::try_from(self.rotation_sequence)
                .unwrap_or(i64::MAX)
                .into(),
        );
        if let Some(v) = &self.staged_version {
            t.insert("staged_version".into(), v.clone().into());
        }
        if let Some(v) = &self.previous_version {
            t.insert("previous_version".into(), v.clone().into());
        }
        t.insert("failed_starts".into(), i64::from(self.failed_starts).into());
        t.insert("skipped_versions".into(), array(&self.skipped_versions));
        if let Some(n) = &self.reinstall_notice {
            let mut e = Table::new();
            e.insert("message_id".into(), n.message_id.clone().into());
            e.insert("download_url".into(), n.download_url.clone().into());
            t.insert("reinstall_notice".into(), Value::Table(e));
        }
        t
    }
}

/// Why a manifest or artifact was discarded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reject {
    /// Not the JSON this version understands.
    Malformed(String),
    /// The signature does not verify with an accepted key.
    BadSignature,
    /// The signing key was revoked.
    Revoked,
    /// A key rotation signed by anything but the backup key.
    RotationNotSignedByBackup,
    /// A rotation with a sequence number that is not higher than the last accepted one.
    RotationReplay,
    /// Not newer than the running version.
    NotNewer,
    /// This release failed to start here before and is not offered again.
    Skipped,
    /// No download for this platform.
    NoArtifact,
    /// The download's SHA-256 differs from the manifest.
    HashMismatch,
    /// The download's signature does not verify.
    ArtifactSignature,
}

/// A download for this platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    /// Where to fetch it.
    pub url: String,
    /// Expected SHA-256, lower-case hex.
    pub sha256: String,
    /// Its minisign signature (the text of a `.minisig` file).
    pub signature: String,
}

/// A release to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// The new version.
    pub version: Version,
    /// What to download.
    pub artifact: Artifact,
}

/// A manifest that passed verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// The state to keep: rotation and notice applied.
    pub state: UpdaterState,
    /// The release to download.
    pub offer: Offer,
}

const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.trim().bytes().filter(|c| *c != b'=') {
        acc = (acc << 6) | u32::try_from(B64.iter().position(|t| *t == c)?).ok()?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from(acc >> bits).ok()?);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The key id of a base64 public key: the 8 bytes after the 2-byte algorithm, as lower-case
/// hex. This is what `revoke` lists and `revoked_keys` hold.
#[must_use]
pub fn key_id(public_key: &str) -> Option<String> {
    let bytes = base64_decode(public_key)?;
    (bytes.len() == 42).then(|| lower_hex(&bytes[2..10]))
}

fn verifies(public_key: &str, data: &[u8], signature: &str) -> bool {
    let (Ok(key), Ok(sig)) = (
        PublicKey::from_base64(public_key.trim()),
        Signature::decode(signature),
    ) else {
        return false;
    };
    key.verify(data, &sig, false).is_ok()
}

fn lower_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

fn text<'a>(v: &'a serde_json::Value, key: &str) -> Result<&'a str, Reject> {
    v.get(key)
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| Reject::Malformed(format!("missing {key}")))
}

/// The key in force: one accepted through rotation, else the built-in one.
#[must_use]
pub fn current_key<'a>(keys: &'a Keys, state: &'a UpdaterState) -> &'a str {
    state.current_key.as_deref().unwrap_or(&keys.current)
}

fn not_revoked(key: &str, state: &UpdaterState) -> Result<(), Reject> {
    let id = key_id(key).ok_or_else(|| Reject::Malformed("bad key".into()))?;
    if state.revoked_keys.contains(&id) {
        Err(Reject::Revoked)
    } else {
        Ok(())
    }
}

/// Checks a manifest and its signature. `platform` is the manifest's artifact key, such as
/// `linux-x86_64`. Nothing is trusted until every check passes.
///
/// # Errors
///
/// The first check that failed; the manifest is to be discarded.
pub fn evaluate(
    manifest: &[u8],
    signature: &str,
    keys: &Keys,
    state: &UpdaterState,
    running: &str,
    platform: &str,
) -> Result<Verified, Reject> {
    let json: serde_json::Value =
        serde_json::from_slice(manifest).map_err(|e| Reject::Malformed(e.to_string()))?;
    if json
        .get("schema_version")
        .and_then(serde_json::Value::as_i64)
        != Some(MANIFEST_SCHEMA)
    {
        return Err(Reject::Malformed("unsupported schema_version".into()));
    }
    let mut next = state.clone();
    let rotation = json.get("key_rotation").filter(|r| !r.is_null());
    let signed_by_current;
    if let Some(r) = rotation {
        // Only the offline backup key may change keys.
        not_revoked(&keys.backup, state)?;
        if !verifies(&keys.backup, manifest, signature) {
            let key = current_key(keys, state);
            return Err(if verifies(key, manifest, signature) {
                Reject::RotationNotSignedByBackup
            } else {
                Reject::BadSignature
            });
        }
        let sequence = r
            .get("sequence")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| Reject::Malformed("missing rotation sequence".into()))?;
        if sequence <= state.rotation_sequence {
            return Err(Reject::RotationReplay);
        }
        let new_key = text(r, "new_current_key")?;
        key_id(new_key).ok_or_else(|| Reject::Malformed("bad new_current_key".into()))?;
        next.current_key = Some(new_key.to_owned());
        next.rotation_sequence = sequence;
        for id in r
            .get("revoke")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_str)
        {
            let id = id.to_ascii_lowercase();
            if !next.revoked_keys.contains(&id) {
                next.revoked_keys.push(id);
            }
        }
        signed_by_current = false;
    } else {
        let key = current_key(keys, state);
        not_revoked(key, state)?;
        if !verifies(key, manifest, signature) {
            return Err(Reject::BadSignature);
        }
        signed_by_current = true;
    }

    let version = Version::parse(text(&json, "version")?)
        .ok_or_else(|| Reject::Malformed("bad version".into()))?;
    let running =
        Version::parse(running).ok_or_else(|| Reject::Malformed("bad running version".into()))?;
    if version <= running {
        return Err(Reject::NotNewer);
    }
    if state
        .skipped_versions
        .iter()
        .any(|s| *s == version.to_string())
    {
        return Err(Reject::Skipped);
    }
    let a = json
        .get("artifacts")
        .and_then(|a| a.get(platform))
        .ok_or(Reject::NoArtifact)?;
    let artifact = Artifact {
        url: text(a, "url")?.to_owned(),
        sha256: text(a, "sha256")?.to_ascii_lowercase(),
        signature: text(a, "signature")?.to_owned(),
    };
    // The notice is honoured only on a manifest the release key signed, and only shown.
    if signed_by_current
        && let Some(n) = json.get("notice").filter(|n| {
            n.get("kind").and_then(serde_json::Value::as_str) == Some("reinstall_required")
        })
    {
        next.reinstall_notice = Some(ReinstallNotice {
            message_id: text(n, "message_id")?.to_owned(),
            download_url: text(n, "download_url")?.to_owned(),
        });
    }
    Ok(Verified {
        state: next,
        offer: Offer { version, artifact },
    })
}

/// Checks a downloaded file against the offer, with the key in force after
/// [`Verified::state`].
///
/// # Errors
///
/// [`Reject::HashMismatch`] or [`Reject::ArtifactSignature`]; the file is to be deleted.
pub fn verify_artifact(
    bytes: &[u8],
    offer: &Offer,
    keys: &Keys,
    state: &UpdaterState,
) -> Result<(), Reject> {
    if lower_hex(&Sha256::digest(bytes)) != offer.artifact.sha256 {
        return Err(Reject::HashMismatch);
    }
    let key = current_key(keys, state);
    not_revoked(key, state)?;
    if verifies(key, bytes, &offer.artifact.signature) {
        Ok(())
    } else {
        Err(Reject::ArtifactSignature)
    }
}
