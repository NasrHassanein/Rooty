#!/usr/bin/env bash
# Starts the disposable OpenSSH fixture (T007): three containers on a private network,
# published on 127.0.0.1 only, and writes tests/fixtures/sshd/config for Rooty and ssh.
#   target  127.0.0.1:2201  key login       (also reachable as "target" inside the network)
#   jump    127.0.0.1:2202  key login, jump host for via-jump
#   pwonly  127.0.0.1:2203  password login only (password: rooty-test)
# Aliases in the written config: target, via-jump, pwonly, unknown-key (target under a
# HostKeyAlias that is not in known_hosts, so the first connection asks about the key).
# Uses podman, or docker if podman is missing. Stop with down.sh.
set -euo pipefail
dir="$(cd "$(dirname "$0")" && pwd)"
engine="$(command -v podman || command -v docker || true)"
[[ -n "$engine" ]] || { echo "podman or docker is required" >&2; exit 1; }
image=localhost/rooty-sshd-fixture:1
net=rooty-fixture
keys="$dir/keys"

mkdir -p "$keys/hostkeys"
[[ -f "$keys/client_ed25519" ]] || ssh-keygen -q -t ed25519 -N '' -C rooty-fixture -f "$keys/client_ed25519"
cp "$keys/client_ed25519.pub" "$keys/authorized_keys"
for role in target jump pwonly; do
  [[ -f "$keys/hostkeys/${role}_ed25519" ]] || ssh-keygen -q -t ed25519 -N '' -C "$role" -f "$keys/hostkeys/${role}_ed25519"
done
chmod 0644 "$keys/authorized_keys" "$keys"/hostkeys/*

"$engine" build -q -t "$image" -f "$dir/Containerfile" "$dir" >/dev/null
"$engine" network exists "$net" 2>/dev/null || "$engine" network create "$net" >/dev/null
start() { # name role port
  "$engine" rm -f "rooty-$1" >/dev/null 2>&1 || true
  "$engine" run -d --name "rooty-$1" --network "$net" --network-alias "$1" \
    -p "127.0.0.1:$3:22" -e "ROLE=$2" -v "$keys:/fixture:ro,Z" "$image" >/dev/null
}
start target target 2201
start jump jump 2202
start pwonly pwonly 2203

# known_hosts: target, jump and pwonly are known; "unknown-key" is deliberately absent.
{
  for pair in target:2201 jump:2202 pwonly:2203; do
    role="${pair%%:*}" port="${pair##*:}"
    printf '[127.0.0.1]:%s %s\n' "$port" "$(cut -d' ' -f1,2 "$keys/hostkeys/${role}_ed25519.pub")"
  done
  printf 'target %s\n' "$(cut -d' ' -f1,2 "$keys/hostkeys/target_ed25519.pub")"
} > "$keys/known_hosts"
: > "$keys/known_hosts_acceptnew"   # emptied on every start so accept-new really adds a key

cat > "$dir/config" <<CONF
# Written by up.sh — do not edit.
Host target
    HostName 127.0.0.1
    Port 2201
Host fixture-jump
    HostName 127.0.0.1
    Port 2202
Host via-jump
    HostName target
    Port 22
    ProxyJump fixture-jump
Host pwonly
    HostName 127.0.0.1
    Port 2203
    IdentitiesOnly yes
Host unknown-key
    HostName 127.0.0.1
    Port 2201
    HostKeyAlias rooty-unknown-key
# Relaxed host-key policies (FR-016c; same settings as configs/relaxed.conf).
Host relaxed-no
    HostName 127.0.0.1
    Port 2201
    HostKeyAlias rooty-relaxed-no
    StrictHostKeyChecking no
Host relaxed-acceptnew
    HostName 127.0.0.1
    Port 2201
    HostKeyAlias rooty-relaxed-acceptnew
    StrictHostKeyChecking accept-new
    UserKnownHostsFile $keys/known_hosts_acceptnew
Host relaxed-devnull
    HostName 127.0.0.1
    Port 2201
    UserKnownHostsFile /dev/null
Host relaxed-no relaxed-acceptnew relaxed-devnull
    User rooty
    IdentityFile $keys/client_ed25519
    IdentitiesOnly yes
Host target fixture-jump via-jump pwonly unknown-key
    User rooty
    IdentityFile $keys/client_ed25519
    IdentitiesOnly yes
    UserKnownHostsFile $keys/known_hosts
    StrictHostKeyChecking yes
CONF

for port in 2201 2202 2203; do
  for _ in $(seq 1 50); do
    (exec 3<>/dev/tcp/127.0.0.1/$port) 2>/dev/null && break
    sleep 0.2
  done
done
echo "sshd fixture up; config: $dir/config"
