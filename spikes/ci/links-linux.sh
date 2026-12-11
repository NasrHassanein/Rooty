#!/usr/bin/env bash
# Spike T012 on Linux CI: tray via StatusNotifierItem (ksni) and a rooty:// handler
# registered through a .desktop file. Run inside `dbus-run-session`.
set -u
BIN=$(cd "${BIN:-target/debug}" && pwd); OUT=${OUT:-spike-out}; mkdir -p "$OUT"
LOG=$(python3 -c 'import tempfile;print(tempfile.gettempdir())')/rooty-spike-links.log; rm -f "$LOG"
export DISPLAY=:98; Xvfb :98 -screen 0 1024x768x24 >/dev/null 2>&1 & sleep 1
SPIKE_SECONDS=6 "$BIN/tray_probe" &
tpid=$!
sleep 3
echo "SPIKE tray sni_watcher=$(gdbus call --session -d org.kde.StatusNotifierWatcher -o /StatusNotifierWatcher -m org.freedesktop.DBus.Properties.Get org.kde.StatusNotifierWatcher RegisteredStatusNotifierItems 2>&1)"
echo "SPIKE tray sni_names=$(gdbus call --session -d org.freedesktop.DBus -o /org/freedesktop/DBus -m org.freedesktop.DBus.ListNames | tr ',' '\n' | grep -i -c StatusNotifierItem)"
wait $tpid
apps=$HOME/.local/share/applications; mkdir -p "$apps"
cat > "$apps/rooty-spike.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=Rooty Spike
Exec=$BIN/tray_probe %u
MimeType=x-scheme-handler/rooty;
NoDisplay=true
DESK
update-desktop-database "$apps" 2>/dev/null || true
xdg-mime default rooty-spike.desktop x-scheme-handler/rooty
echo "SPIKE tray xdg_mime_query=$(xdg-mime query default x-scheme-handler/rooty)"
SPIKE_SECONDS=3 gio open "rooty://open/web1?tab=new" 2>&1 | sed 's/^/SPIKE tray gio_open=/'
sleep 5
cat "$LOG" 2>/dev/null | tee "$OUT/links-linux.log"
