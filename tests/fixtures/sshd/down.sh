#!/usr/bin/env bash
# Stops and removes the sshd fixture started by up.sh. Keys and config are kept.
set -uo pipefail
engine="$(command -v podman || command -v docker || true)"
[[ -n "$engine" ]] || exit 0
"$engine" rm -f rooty-target rooty-jump rooty-pwonly >/dev/null 2>&1
"$engine" network rm rooty-fixture >/dev/null 2>&1
echo "sshd fixture down"
