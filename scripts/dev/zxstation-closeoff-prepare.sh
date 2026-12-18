#!/usr/bin/env bash
# Phase 1 of the zxstation close-off (D10).
# Run with sudo.  Everything here is reversible.
#
# What it does:
#   1. Creates an admin account (scadmin) with sudo + docker + lxd
#   2. Installs rootlesskit and slirp4netns for rootless Docker
#   3. Configures rootless Docker storage on /develop (home is 96% full)
#   4. Sets up rootless Docker for zxsanny
#   5. Migrates sunnycloud-pg18 from the shared daemon to rootless Docker
#
# After this script: verify rootless Docker works, then run
#   zxstation-closeoff-lock.sh

set -euo pipefail

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

info()  { echo -e "${GREEN}[prepare]${NC} $*"; }
warn()  { echo -e "${YELLOW}[prepare]${NC} $*"; }
err()   { echo -e "${RED}[prepare]${NC} $*" >&2; }

if [[ $EUID -ne 0 ]]; then
  err "Run with sudo: sudo $0"
  exit 1
fi

ADMIN=scadmin
DEV_USER=zxsanny
ROOTLESS_DATA=/develop/$DEV_USER/.local/share/docker

# --- 1. Admin account ---

if id "$ADMIN" &>/dev/null; then
  info "Admin account '$ADMIN' already exists"
else
  info "Creating admin account '$ADMIN' (sudo + docker + lxd + bellator)"
  useradd -m -s /bin/bash -G sudo,docker,lxd,bellator "$ADMIN"
  warn "Set a password afterward:  sudo passwd $ADMIN"
fi

# Make sure the admin is in the right groups even if the account existed
for grp in sudo docker lxd bellator; do
  if getent group "$grp" &>/dev/null; then
    usermod -aG "$grp" "$ADMIN" 2>/dev/null || true
  fi
done
info "Admin groups: $(id -nG "$ADMIN")"

# --- 2. Install rootless Docker dependencies ---

NEED_INSTALL=()
dpkg -s rootlesskit &>/dev/null || NEED_INSTALL+=(rootlesskit)
dpkg -s slirp4netns &>/dev/null || NEED_INSTALL+=(slirp4netns)

if [[ ${#NEED_INSTALL[@]} -gt 0 ]]; then
  info "Installing: ${NEED_INSTALL[*]}"
  apt-get update -qq
  apt-get install -y "${NEED_INSTALL[@]}"
else
  info "rootlesskit and slirp4netns already installed"
fi

# --- 3. Configure rootless Docker storage on /develop ---
# /home is on the root partition (96% full, 21 GB free).
# Rootless Docker images go to /develop instead.

ROOTLESS_CONFIG="/home/$DEV_USER/.config/docker"
if [[ -f "$ROOTLESS_CONFIG/daemon.json" ]]; then
  info "Rootless Docker config already exists at $ROOTLESS_CONFIG/daemon.json"
else
  info "Pointing rootless Docker storage to $ROOTLESS_DATA"
  su - "$DEV_USER" -c "mkdir -p '$ROOTLESS_DATA'"
  su - "$DEV_USER" -c "mkdir -p '$ROOTLESS_CONFIG'"
  su - "$DEV_USER" -c "cat > '$ROOTLESS_CONFIG/daemon.json' << 'INNER_EOF'
{
  \"data-root\": \"$ROOTLESS_DATA\"
}
INNER_EOF"
fi

# --- 4. Set up rootless Docker for zxsanny ---

# Check subuid/subgid
if ! grep -q "^$DEV_USER:" /etc/subuid 2>/dev/null; then
  info "Adding subuid/subgid for $DEV_USER"
  usermod --add-subuids 100000-165535 "$DEV_USER"
  usermod --add-subgids 100000-165535 "$DEV_USER"
fi

# Enable lingering (needed for rootless Docker to persist across logouts)
if loginctl show-user "$DEV_USER" 2>/dev/null | grep -q 'Linger=yes'; then
  info "Lingering already enabled for $DEV_USER"
else
  info "Enabling lingering for $DEV_USER"
  loginctl enable-linger "$DEV_USER"
fi

# Install rootless Docker as the user
SETUP_TOOL=/usr/share/docker.io/contrib/dockerd-rootless-setuptool.sh
if su - "$DEV_USER" -c "systemctl --user is-active docker" &>/dev/null; then
  info "Rootless Docker already running for $DEV_USER"
else
  info "Installing rootless Docker for $DEV_USER"
  # The setup tool must run as the user, with XDG_RUNTIME_DIR set
  RUNTIME_DIR="/run/user/$(id -u "$DEV_USER")"
  su - "$DEV_USER" -c "PATH=/usr/share/docker.io/contrib:\$PATH XDG_RUNTIME_DIR=$RUNTIME_DIR $SETUP_TOOL install --force" || {
    err "Rootless Docker setup failed.  Check the output above."
    err "Common fix: make sure $DEV_USER has a login session (su - $DEV_USER) and retry."
    exit 1
  }
  su - "$DEV_USER" -c "systemctl --user enable docker"
fi

# --- 5. Migrate sunnycloud-pg18 to rootless Docker ---

RUNTIME_DIR="/run/user/$(id -u "$DEV_USER")"
ROOTLESS_SOCK="$RUNTIME_DIR/docker.sock"

# Pull the image into rootless Docker first
info "Pulling postgres:18-trixie into rootless Docker"
su - "$DEV_USER" -c "DOCKER_HOST=unix://$ROOTLESS_SOCK docker pull postgres:18-trixie" || {
  warn "Pull failed — rootless Docker may not be running.  Continuing anyway."
}

# Check if the shared-daemon container is running
if docker ps --format '{{.Names}}' | grep -q '^sunnycloud-pg18$'; then
  info "Stopping sunnycloud-pg18 on the shared daemon"
  docker stop sunnycloud-pg18
  docker rm sunnycloud-pg18
else
  info "sunnycloud-pg18 is not running on the shared daemon"
fi

# Start on rootless Docker
if su - "$DEV_USER" -c "DOCKER_HOST=unix://$ROOTLESS_SOCK docker ps --format '{{.Names}}'" 2>/dev/null | grep -q '^sunnycloud-pg18$'; then
  info "sunnycloud-pg18 already running on rootless Docker"
else
  info "Starting sunnycloud-pg18 on rootless Docker"
  su - "$DEV_USER" -c "DOCKER_HOST=unix://$ROOTLESS_SOCK docker run -d \
    --name sunnycloud-pg18 \
    --restart unless-stopped \
    -p 127.0.0.1:57432:5432 \
    -e POSTGRES_PASSWORD=dev \
    -e PGDATA=/var/lib/postgresql/data \
    postgres:18-trixie" || {
    warn "Could not start sunnycloud-pg18 on rootless Docker."
    warn "Start it by hand after verifying rootless Docker works."
  }
fi

# --- Done ---

echo ""
info "Phase 1 done.  Verify rootless Docker:"
echo ""
echo "  # In a NEW shell as $DEV_USER:"
echo "  export DOCKER_HOST=unix://$ROOTLESS_SOCK"
echo "  docker info | grep -i rootless   # should say: rootless: true"
echo "  docker ps                         # should show sunnycloud-pg18"
echo "  psql -h 127.0.0.1 -p 57432 -U postgres -c 'SELECT 1'"
echo ""
echo "  # Then run phase 2:"
echo "  sudo scripts/dev/zxstation-closeoff-lock.sh"
