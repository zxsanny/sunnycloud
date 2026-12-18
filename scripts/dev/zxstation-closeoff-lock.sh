#!/usr/bin/env bash
# Phase 2 of the zxstation close-off (D10).
# Run with sudo, AFTER phase 1 (zxstation-closeoff-prepare.sh) and
# AFTER verifying that rootless Docker works for zxsanny.
#
# What it does:
#   1. Removes zxsanny from docker, lxd, sudo groups
#   2. Optionally removes mechanic, rgb, mihal from docker
#   3. Sets up SSH for the admin account (rig deploys)
#   4. Verifies the close-off
#
# This is irreversible without root or the admin account.

set -euo pipefail

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

info()  { echo -e "${GREEN}[lock]${NC} $*"; }
warn()  { echo -e "${YELLOW}[lock]${NC} $*"; }
err()   { echo -e "${RED}[lock]${NC} $*" >&2; }

if [[ $EUID -ne 0 ]]; then
  err "Run with sudo: sudo $0"
  exit 1
fi

ADMIN=scadmin
DEV_USER=zxsanny

# --- Pre-flight ---

if ! id "$ADMIN" &>/dev/null; then
  err "Admin account '$ADMIN' does not exist.  Run zxstation-closeoff-prepare.sh first."
  exit 1
fi

RUNTIME_DIR="/run/user/$(id -u "$DEV_USER")"
ROOTLESS_SOCK="$RUNTIME_DIR/docker.sock"
if ! su - "$DEV_USER" -c "DOCKER_HOST=unix://$ROOTLESS_SOCK docker info" &>/dev/null; then
  err "Rootless Docker is not running for $DEV_USER."
  err "Verify phase 1 completed, then: su - $DEV_USER -c 'systemctl --user start docker'"
  exit 1
fi

info "Pre-flight passed: admin exists, rootless Docker running"

# --- 1. Remove zxsanny from docker, lxd, sudo ---

info "Removing $DEV_USER from docker, lxd, sudo groups"
for grp in docker lxd sudo; do
  if id -nG "$DEV_USER" | tr ' ' '\n' | grep -qx "$grp"; then
    gpasswd -d "$DEV_USER" "$grp"
    info "  removed from $grp"
  else
    info "  already not in $grp"
  fi
done

# --- 2. Other users (optional) ---

echo ""
warn "Other users in the docker group:"
for user in mechanic rgb mihal; do
  if id "$user" &>/dev/null && id -nG "$user" | tr ' ' '\n' | grep -qx docker; then
    echo "  $user"
  fi
done
echo ""
echo "To remove them too (requires rootless Docker setup for each, or they use $ADMIN):"
echo "  sudo gpasswd -d mechanic docker"
echo "  sudo gpasswd -d rgb docker"
echo "  sudo gpasswd -d mihal docker"
echo ""

# --- 3. Admin SSH for rig deploys ---

ADMIN_SSH="/home/$ADMIN/.ssh"
if [[ -d "$ADMIN_SSH" ]] && ls "$ADMIN_SSH"/id_* &>/dev/null; then
  info "Admin SSH keys already exist"
else
  info "Setting up SSH for $ADMIN (rig deploys)"
  mkdir -p "$ADMIN_SSH"

  if [[ -f "/home/$DEV_USER/.ssh/config" ]]; then
    cp "/home/$DEV_USER/.ssh/config" "$ADMIN_SSH/config"
    info "  copied SSH config (rig alias)"
  fi

  echo ""
  echo "Choose one:"
  echo "  a) Copy existing keys:  sudo cp /home/$DEV_USER/.ssh/id_* $ADMIN_SSH/"
  echo "  b) Generate new keys:   sudo -u $ADMIN ssh-keygen -t ed25519"
  echo ""
  echo "Then: sudo chown -R $ADMIN: $ADMIN_SSH && sudo chmod 700 $ADMIN_SSH && sudo chmod 600 $ADMIN_SSH/*"
  echo "And add the public key to rig's authorized_keys."
fi

# --- 4. Verify ---

echo ""
info "=== Verification ==="

echo ""
info "$DEV_USER groups (should NOT contain docker, lxd, sudo):"
# Need a fresh login to see group changes — use getent instead
GROUPS_NOW=$(id -nG "$DEV_USER")
echo "  $GROUPS_NOW"

for grp in docker lxd sudo; do
  if echo "$GROUPS_NOW" | tr ' ' '\n' | grep -qx "$grp"; then
    warn "  STILL IN $grp — the running session keeps old groups."
    warn "  $DEV_USER must log out and back in for the change to take effect."
  fi
done

echo ""
info "$ADMIN groups (should contain docker, lxd, sudo):"
echo "  $(id -nG "$ADMIN")"

echo ""
info "Rootless Docker for $DEV_USER:"
su - "$DEV_USER" -c "DOCKER_HOST=unix://$ROOTLESS_SOCK docker ps --format 'table {{.Names}}\t{{.Status}}'" 2>/dev/null || warn "Could not list rootless containers"

echo ""
info "Shared daemon containers (managed by $ADMIN):"
docker ps --format 'table {{.Names}}\t{{.Status}}' | head -20

echo ""
info "=== Done ==="
echo ""
echo "What to do next:"
echo "  1. Log out and back in as $DEV_USER to apply group changes"
echo "  2. Verify: 'docker ps' should fail (permission denied)"
echo "  3. Verify: 'DOCKER_HOST=unix://$ROOTLESS_SOCK docker ps' should work"
echo "  4. Set DOCKER_HOST in $DEV_USER's shell profile:"
echo "     echo 'export DOCKER_HOST=unix://$ROOTLESS_SOCK' >> /home/$DEV_USER/.bashrc"
echo "  5. Set up SSH keys for $ADMIN (see above)"
echo "  6. Consider removing mechanic/rgb/mihal from docker (see above)"
