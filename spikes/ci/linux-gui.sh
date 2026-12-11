#!/usr/bin/env bash
# Spike T009/T013 on Linux CI: Xvfb + AT-SPI bus, dump the tree, inject keys under
# us/fr/de layouts, screenshot at 1x and 2x. Run inside `dbus-run-session`.
set -u
BIN=${BIN:-target/debug}
OUT=${OUT:-spike-out}
mkdir -p "$OUT"
export DISPLAY=:99
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
sleep 1
/usr/libexec/at-spi-bus-launcher --launch-immediately >/dev/null 2>&1 &
sleep 1
gsettings set org.gnome.desktop.interface toolkit-accessibility true 2>/dev/null || true
export NO_AT_BRIDGE=0 GTK_MODULES=gail:atk-bridge
# Window manager so focus and key events work.
(command -v openbox >/dev/null && openbox >/dev/null 2>&1 &) || true
sleep 1

for scale in 1 2; do
  SPIKE_SECONDS=14 SPIKE_SCALE=$scale "$BIN/ui_probe" > "$OUT/ui-linux-x$scale.log" 2>&1 &
  pid=$!
  sleep 5
  python3 ci/atspi_dump.py "Rooty Spike" > "$OUT/atspi-x$scale.log" 2>&1
  import -window root "$OUT/screen-linux-x$scale.png" 2>/dev/null || true
  if [ "$scale" = 1 ]; then
    wid=$(xdotool search --name "Rooty Spike" | head -1)
    xdotool windowactivate --sync "$wid" 2>/dev/null; xdotool windowfocus --sync "$wid" 2>/dev/null
    for layout in us fr de; do
      setxkbmap "$layout"
      echo "SPIKE ui layout=$layout" >> "$OUT/keys-linux.log"
      # Physical keys: digit-row 1 (AD/AE01), Q/A position (AD01), Y/Z position (AB01), comma row.
      for code in 10 24 52 59; do
        sym=$(xmodmap -pke | awk -v c=$code '$2==c {print $4}')
        echo "SPIKE ui inject layout=$layout keycode=$code sym=$sym" >> "$OUT/keys-linux.log"
        xdotool key --window "$wid" "ctrl+shift+$sym"
        sleep 0.3
      done
    done
    setxkbmap us
  fi
  wait $pid
done
cat "$OUT"/atspi-x1.log
grep -h "SPIKE ui" "$OUT"/ui-linux-x1.log | head -60
