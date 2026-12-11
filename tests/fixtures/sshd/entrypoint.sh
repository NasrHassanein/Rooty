#!/bin/sh
# ROLE=target|jump : key login only.  ROLE=pwonly : password login only.
set -eu
mkdir -p /home/rooty/.ssh
cp /fixture/authorized_keys /home/rooty/.ssh/authorized_keys
chown -R rooty:rooty /home/rooty/.ssh && chmod 700 /home/rooty/.ssh && chmod 600 /home/rooty/.ssh/authorized_keys
cp /fixture/hostkeys/"$ROLE"_ed25519 /etc/ssh/ssh_host_ed25519_key
chmod 600 /etc/ssh/ssh_host_ed25519_key
cat > /etc/ssh/sshd_config <<CONF
HostKey /etc/ssh/ssh_host_ed25519_key
PermitRootLogin no
AllowTcpForwarding yes
PrintMotd no
CONF
if [ "$ROLE" = pwonly ]; then
  printf 'PubkeyAuthentication no\nPasswordAuthentication yes\nKbdInteractiveAuthentication no\n' >> /etc/ssh/sshd_config
else
  printf 'PubkeyAuthentication yes\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n' >> /etc/ssh/sshd_config
fi
exec /usr/sbin/sshd -D -e
