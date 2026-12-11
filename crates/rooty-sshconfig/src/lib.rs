//! Lossless OpenSSH client-config parser and writer: reads `~/.ssh/config` and its includes
//! byte-for-byte, resolves effective settings, and edits `#rooty:tags` comment lines only
//! (FR-002, FR-004, FR-006, FR-013).
#![deny(missing_docs)]
