# Where Rooty keeps its data, and how to remove it

Rooty keeps its own files in four per-user folders. It never writes to your SSH files except
when you ask it to change tags, and then only the comment lines it owns in `~/.ssh/config`,
with a backup in `~/.ssh/.rooty-backups/`.

| What | Linux | Flatpak | macOS | Windows |
|------|-------|---------|-------|---------|
| Settings, keymap, imported themes (`config`) | `$XDG_CONFIG_HOME/rooty` (`~/.config/rooty`) | `~/.var/app/dev.rooty.Rooty/config/rooty` | `~/Library/Application Support/dev.rooty.Rooty` | `%APPDATA%\rooty\Rooty\config` |
| Tab layout, connection history, unsent crash reports (`state`) | `$XDG_STATE_HOME/rooty` (`~/.local/state/rooty`) | `~/.var/app/dev.rooty.Rooty/.local/state/rooty` | `…/dev.rooty.Rooty/state` | `%LOCALAPPDATA%\rooty\Rooty\state` |
| Update state and the previous version (`data`) | `$XDG_DATA_HOME/rooty` (`~/.local/share/rooty`) | `~/.var/app/dev.rooty.Rooty/data/rooty` | same folder as settings | `%LOCALAPPDATA%\rooty\Rooty\data` |
| Logs | `state/logs` | `state/logs` | `~/Library/Logs/Rooty` | `%LOCALAPPDATA%\rooty\Rooty\logs` |

Sockets for the running app are in a short folder: `$XDG_RUNTIME_DIR/rooty` on Linux,
`$TMPDIR/rooty-<user>` on macOS, a named pipe on Windows. They disappear when Rooty quits.

Saved passwords and key passphrases are not in these folders. They are in the system
credential store (Windows Credential Manager, the macOS Keychain, or the Secret Service on
Linux) under the service name `dev.rooty.Rooty`.

On Windows the installed program is in `%LOCALAPPDATA%\Programs\Rooty\`: `Rooty.exe` (the
launcher), `launcher.toml`, and one `app-<version>` folder per version.

## Reset Rooty…

*Settings → Privacy and data → Reset Rooty…* lists exactly what will be deleted and asks for
confirmation. It removes the four folders above (settings, keyboard shortcuts, imported
themes, connection history, tab layout, update state, logs, crash reports not yet sent), then
starts Rooty again as on a first launch. Deleting saved passwords and passphrases from the
credential store is a separate option that is off by default. For the AppImage, Reset also
removes the `rooty://` link registration.

Reset never changes anything under `~/.ssh`: not your config and its tags, not `known_hosts`,
not Rooty's backups in `~/.ssh/.rooty-backups/`. If a configured Rooty folder would reach
`~/.ssh`, your home folder or anything above it, Reset leaves that folder alone.

## Removing Rooty

- **Windows installer:** uninstalling offers the same removal, unchecked by default.
- **macOS (drag to Trash), Linux packages (deb, rpm), Flatpak, AppImage:** these cannot act
  for your user at uninstall time. Run *Reset Rooty…* first if you want the data gone, or
  delete the folders above yourself. For the Flatpak, `flatpak uninstall --delete-data
  dev.rooty.Rooty` removes `~/.var/app/dev.rooty.Rooty`.
