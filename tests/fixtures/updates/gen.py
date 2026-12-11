#!/usr/bin/env python3
"""Regenerates the updater test fixtures (T008; contracts/update-manifest.md).

Creates fresh Ed25519 keys every run, writes only PUBLIC keys and signed files, and throws
the private keys away, so no signing secret is ever committed. Requires the `cryptography`
package. Run from anywhere: `python3 tests/fixtures/updates/gen.py`.
"""

import base64
import hashlib
import json
import os
import pathlib

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat

HERE = pathlib.Path(__file__).resolve().parent


class Key:
    def __init__(self, name: str):
        self.name = name
        self.private = Ed25519PrivateKey.generate()
        self.keynum = os.urandom(8)
        self.public = self.private.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)

    @property
    def key_id(self) -> str:
        return f"{int.from_bytes(self.keynum, 'little'):016X}"

    def public_text(self) -> str:
        blob = base64.b64encode(b"Ed" + self.keynum + self.public).decode()
        return f"untrusted comment: minisign public key {self.key_id}\n{blob}\n"

    def sign(self, data: bytes, file_name: str) -> str:
        """minisign signature over BLAKE2b-512 of the data (algorithm "ED")."""
        digest = hashlib.blake2b(data, digest_size=64).digest()
        signature = self.private.sign(digest)
        trusted = f"timestamp:1767225600\tfile:{file_name}\thashed".encode()
        global_signature = self.private.sign(signature + trusted)
        return (
            f"untrusted comment: signature from rooty test key {self.name}\n"
            f"{base64.b64encode(b'ED' + self.keynum + signature).decode()}\n"
            f"trusted comment: {trusted.decode()}\n"
            f"{base64.b64encode(global_signature).decode()}\n"
        )


def write(name: str, data: bytes) -> None:
    (HERE / name).write_bytes(data)


def manifest(version: str, artifact_sha: str, artifact_sig: str, **extra) -> bytes:
    entry = {"url": "artifact.bin", "sha256": artifact_sha, "signature": artifact_sig}
    body = {
        "schema_version": 1,
        "version": version,
        "released_at": "2027-01-15T12:00:00Z",
        "min_supported_from": "0.1.0",
        "artifacts": {
            platform: entry
            for platform in ("macos-aarch64", "macos-x86_64", "windows-x86_64", "linux-x86_64")
        },
    }
    body.update(extra)
    return (json.dumps(body, indent=2) + "\n").encode()


def main() -> None:
    current, backup, rotated, replayed = (Key(n) for n in ("current", "backup", "rotated", "replayed"))
    for key in (current, backup, rotated, replayed):
        write(f"{key.name}.pub", key.public_text().encode())

    artifact = b"rooty test artifact 9.9.0\n"
    write("artifact.bin", artifact)
    artifact_sig = current.sign(artifact, "artifact.bin")
    write("artifact.bin.minisig", artifact_sig.encode())
    artifact_sha = hashlib.sha256(artifact).hexdigest()
    sig_line = artifact_sig.splitlines()[1]

    def signed(name: str, body: bytes, key: Key) -> None:
        write(name, body)
        write(name + ".minisig", key.sign(body, name).encode())

    signed("manifest-signed.json", manifest("9.9.0", artifact_sha, sig_line), current)

    good = manifest("9.9.0", artifact_sha, sig_line)
    write("manifest-tampered.json", good.replace(b'"9.9.0"', b'"9.9.1"', 1))
    write("manifest-tampered.json.minisig", current.sign(good, "manifest-tampered.json").encode())

    rotation = {"sequence": 1, "new_current_key": rotated.public_text().splitlines()[1], "revoke": [current.key_id]}
    signed("manifest-rotation-seq1.json", manifest("9.9.0", artifact_sha, sig_line, key_rotation=rotation), backup)

    replay = {"sequence": 1, "new_current_key": replayed.public_text().splitlines()[1], "revoke": [rotated.key_id]}
    signed("manifest-rotation-replay-seq1.json", manifest("9.9.0", artifact_sha, sig_line, key_rotation=replay), backup)

    notice = {"kind": "reinstall_required", "message_id": "reinstall-required-test", "download_url": "https://example.invalid/rooty/download"}
    signed("manifest-reinstall.json", manifest("9.9.0", artifact_sha, sig_line, notice=notice), current)

    print(f"current key {current.key_id}, backup key {backup.key_id}, rotated key {rotated.key_id}")


if __name__ == "__main__":
    main()
