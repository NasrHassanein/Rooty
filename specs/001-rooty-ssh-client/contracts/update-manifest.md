# Contract: Update Manifest

Implements FR-028, FR-028a–d. Owner: `rooty-app` (updater module). Entity:
[data-model.md](../data-model.md) `UpdaterState`. Platform layout: research R13.

## Request

`GET https://<update-host>/rooty/<channel>/manifest.json` and `manifest.json.minisig`
with header `User-Agent: Rooty/<version> (<os>; <arch>)`. No other data is sent.
Checked at start-up and every 6 hours while running; failures are logged at info level
and otherwise ignored.

## Manifest

```json
{
  "schema_version": 1,
  "version": "1.2.0",
  "released_at": "2027-01-15T12:00:00Z",
  "min_supported_from": "1.0.0",
  "artifacts": {
    "macos-aarch64":  { "url": "https://…/Rooty-1.2.0-aarch64.app.tar.gz", "sha256": "…", "signature": "<minisign sig>" },
    "macos-x86_64":   { "url": "…", "sha256": "…", "signature": "…" },
    "windows-x86_64": { "url": "…/Rooty-1.2.0-x64-app.zip", "sha256": "…", "signature": "…" },
    "linux-x86_64":   { "url": "…/Rooty-1.2.0-x86_64.AppImage", "sha256": "…", "signature": "…" }
  }
}
```

## Key rotation (spec FR-028c)

Rooty embeds two Ed25519 public keys: `current` and `backup` (backup's private key kept
offline). A manifest may include:

```json
"key_rotation": {
  "sequence": 3,
  "new_current_key": "<minisign public key>",
  "revoke": ["<key id of old current>"]
}
```

`key_rotation` is honoured only when `manifest.json.minisig` verifies against the
**backup** key. Rooty persists the new current key and revoked key IDs in its updater state
file; revoked keys are never accepted again. A rotation is accepted only if `sequence` is strictly greater
than the highest sequence stored (spec FR-028d).

Optional `"notice": { "kind": "reinstall_required", "message_id": "...", "download_url": "https://…" }`
— honoured only when the manifest verifies with the current key; Rooty shows it as the
"Reinstall required" notice (FR-034: error, not dismissible) and takes no other action.
The "Update ready" (info, dismissible) and "Update rolled back" (warning, dismissible)
notices come from the apply and rollback steps below.

## Verification (all must pass, else discard and log)

1. `manifest.json.minisig` verifies against the current (or, for rotation, backup) key and
   that key is not revoked.
2. `version` > running version (semver).
3. Downloaded artifact's SHA-256 matches; its minisign signature verifies.

## Apply

Staged in the per-user data dir; applied on next start (never closes open sessions); the UI
shows "Update ready — restart to apply". Disabled entirely for deb/rpm and the Flatpak
(`distro-package` build; updates come from the package manager or Flathub).

## Rollback (spec FR-028a)

The previous version is kept in the per-user data dir until the new version records a
successful start (main window shown, settings loaded). A start counter is written before
launch. A start fails if the app crashes before the success point or does not reach it within
60 s (watchdog); a user quit during start-up is not a failure (research R30). On the second
consecutive failed start the launcher restores the previous version
and adds the release version to `skipped_versions` in the updater state file
(`<data dir>/updater.toml`, `schema_version = 1`). On Windows the stable launcher
`Rooty.exe` does this using `launcher.toml` (`current`, `previous`, `failed_starts`); on
macOS and AppImage an early guard at the top of `main` does it before any UI starts.
A skipped version is offered again only if a newer version appears.

