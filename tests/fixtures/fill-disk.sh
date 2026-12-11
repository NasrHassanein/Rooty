#!/usr/bin/env bash
# Simulates a full disk for Rooty's state directory (quickstart S7 step 6; FR-035, R31).
# Linux only: mounts a tiny tmpfs over a directory and fills it.
#   fill-disk.sh <dir>     mount a 1 MiB tmpfs on <dir> and fill it (needs sudo)
#   fill-disk.sh --undo <dir>
# Then start Rooty with XDG_STATE_HOME=<dir> so its state directory is on the full disk.
set -euo pipefail
if [[ "${1:-}" == "--undo" ]]; then
  sudo umount "${2:?usage: fill-disk.sh --undo <dir>}"
  echo "unmounted ${2}"
  exit 0
fi
dir="${1:?usage: fill-disk.sh <dir> | --undo <dir>}"
mkdir -p "$dir"
sudo mount -t tmpfs -o "size=1m,uid=$(id -u),gid=$(id -g),mode=0700" rooty-full "$dir"
dd if=/dev/zero of="$dir/.filler" bs=4k 2>/dev/null || true   # stops at "No space left"
echo "$dir is full ($(df -h "$dir" | awk 'NR==2{print $4}') free). Undo: $0 --undo $dir"
