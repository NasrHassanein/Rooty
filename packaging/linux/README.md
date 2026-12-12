# Linux packaging (T154)

- `dev.rooty.Rooty.desktop` registers the `rooty://` scheme (`x-scheme-handler/rooty`); install it
  to `/usr/share/applications/` for deb/rpm. For the AppImage Rooty registers the scheme itself,
  only when the user turns the link handler on in settings (FR-033a).
- `dev.rooty.Rooty.metainfo.xml` is the AppStream data (also used for Flathub).
- deb and rpm builds use `cargo build --release --features distro-package`, which compiles the
  built-in updater out; the package manager does the updating (FR-028b).
- Still to do by a person: the icon (`dev.rooty.Rooty.svg`), the license identifier, the AppImage
  build script and the signing key for update artifacts.
