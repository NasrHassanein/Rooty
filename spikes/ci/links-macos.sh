#!/usr/bin/env bash
# Spike T012 on a macOS runner: menu-bar icon and rooty:// via an app bundle's
# CFBundleURLTypes, delivered to GPUI's open-URL callback.
set -u
BIN=$(cd "${BIN:-target/debug}" && pwd); OUT=${OUT:-spike-out}; mkdir -p "$OUT"
LOG="${TMPDIR:-/tmp}/rooty-spike-links.log"; LOG=${LOG//\/\//\/}; rm -f "$LOG"
APP="$RUNNER_TEMP/Rooty Spike.app"; mkdir -p "$APP/Contents/MacOS"
cp "$BIN/tray_probe" "$APP/Contents/MacOS/tray_probe"
cat > "$APP/Contents/Info.plist" <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>dev.rooty.spike</string>
<key>CFBundleName</key><string>Rooty Spike</string>
<key>CFBundleExecutable</key><string>tray_probe</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
<key>CFBundleURLTypes</key><array><dict>
<key>CFBundleURLName</key><string>Rooty link</string>
<key>CFBundleURLSchemes</key><array><string>rooty</string></array>
</dict></array>
</dict></plist>
PL
codesign -s - --force "$APP" 2>&1 | sed 's/^/SPIKE tray codesign=/'
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP"
open "rooty://open/web1?tab=new" 2>&1 | sed 's/^/SPIKE tray open=/'
sleep 4
screencapture -x "$OUT/screen-macos-menubar.png" 2>/dev/null || true
sleep 6
cat "$LOG" 2>/dev/null | tee "$OUT/links-macos.log"
