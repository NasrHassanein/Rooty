//! SHA-256 content hashes, used to detect files changed by other programs (FR-013a).

use std::fmt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::{FsError, Result};

/// The SHA-256 hash of a file's bytes (data-model.md `ConfigSource.content_hash`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ContentHash([u8; 32]);

impl ContentHash {
    /// The raw 32 bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Lower-case hex of the first `n` bytes (at most 32), for short identifiers.
    #[must_use]
    pub fn short_hex(&self, n: usize) -> String {
        use fmt::Write as _;
        self.0
            .iter()
            .take(n)
            .fold(String::with_capacity(2 * n), |mut s, b| {
                // Writing to a String cannot fail.
                let _ = write!(s, "{b:02x}");
                s
            })
    }
}

impl fmt::Debug for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentHash({})", self.short_hex(32))
    }
}

impl fmt::Display for ContentHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.short_hex(32))
    }
}

/// Hashes a byte slice.
#[must_use]
pub fn hash_bytes(bytes: &[u8]) -> ContentHash {
    ContentHash(Sha256::digest(bytes).into())
}

/// Reads a file and hashes its bytes.
///
/// # Errors
/// [`FsError::Io`] if the file cannot be read.
pub fn hash_file(path: &Path) -> Result<ContentHash> {
    let bytes = std::fs::read(path).map_err(FsError::io("read", path))?;
    Ok(hash_bytes(&bytes))
}
