#!/usr/bin/env bash
# Spike T009/T013 on a macOS runner: AX tree dump, dark-mode switch timing, screenshots.
set -u
BIN=${BIN:-target/debug}
OUT=${OUT:-spike-out}
mkdir -p "$OUT"
osascript -e 'tell application "System Events" to tell appearance preferences to set dark mode to false' 2>&1 | sed 's/^/SPIKE ui osascript_light=/'
for scale in 1 2; do
  SPIKE_SECONDS=16 SPIKE_SCALE=$scale "$BIN/ui_probe" > "$OUT/ui-macos-x$scale.log" 2>&1 &
  pid=$!
  sleep 5
  swift ci/ax_dump.swift "$pid" > "$OUT/ax-x$scale.log" 2>&1
  screencapture -x "$OUT/screen-macos-x$scale.png" 2>/dev/null || true
  if [ "$scale" = 1 ]; then
    t0=$(python3 -c 'import time;print(int(time.time()*1000))')
    osascript -e 'tell application "System Events" to tell appearance preferences to set dark mode to true' 2>&1 | sed 's/^/SPIKE ui osascript_dark=/'
    echo "SPIKE ui dark_mode_set_epoch_ms=$t0" >> "$OUT/keys-macos.log"
    sleep 2
    screencapture -x "$OUT/screen-macos-dark.png" 2>/dev/null || true
    defaults read -g AppleAccentColor 2>&1 | sed 's/^/SPIKE ui os_accent=/' >> "$OUT/keys-macos.log"
    defaults read com.apple.universalaccess increaseContrast 2>&1 | sed 's/^/SPIKE ui os_increase_contrast=/' >> "$OUT/keys-macos.log"
    osascript -e 'tell application "System Events" to tell appearance preferences to set dark mode to false' >/dev/null 2>&1
  fi
  wait $pid
done
cat "$OUT"/ax-x1.log | head -80
cat "$OUT"/keys-macos.log 2>/dev/null
grep -h "SPIKE ui" "$OUT"/ui-macos-x1.log | head -40
