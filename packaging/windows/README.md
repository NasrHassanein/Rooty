# Windows packaging (T152)

Layout the MSI must produce (research R13): `%LOCALAPPDATA%\Programs\Rooty\Rooty.exe` (the
`rooty-launcher` binary), `launcher.toml` (`current = "<version>"`), and `app-<version>\` holding
`rooty-app.exe`. The MSI also registers `rooty://` under `HKCU\Software\Classes\rooty` and, on
uninstall, offers (unchecked) to remove the data folders listed in `docs/data-locations.md`.
Still to do by a person: the WiX source and the Authenticode certificate.
