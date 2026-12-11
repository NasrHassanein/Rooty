#!/usr/bin/env bash
# Installs the system libraries GPUI needs to compile on Debian/Ubuntu (CI) or Fedora.
set -euo pipefail
if command -v apt-get >/dev/null; then
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    pkg-config libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev \
    libxcb1-dev libfontconfig1-dev libfreetype-dev libvulkan-dev libdbus-1-dev \
    libssl-dev libgtk-3-dev libxdo-dev libayatana-appindicator3-dev
elif command -v dnf >/dev/null; then
  sudo dnf install -y \
    pkgconf-pkg-config libxkbcommon-devel libxkbcommon-x11-devel wayland-devel \
    libxcb-devel fontconfig-devel freetype-devel vulkan-loader-devel dbus-devel \
    openssl-devel gtk3-devel libxdo-devel libayatana-appindicator-gtk3-devel
else
  echo "Unsupported distribution: install the GPUI build dependencies manually." >&2
  exit 1
fi
