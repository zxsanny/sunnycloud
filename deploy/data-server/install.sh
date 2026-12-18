#!/usr/bin/env bash
# Install a SunnyCloud data server on a Linux machine (AZ-4517, ADR-019).
#
# Run as root (or with sudo). Creates a system account, sets up rootless Docker for it,
# places the compose project and systemd service, and stores the join code for the first start.
# The same script serves any data server; nothing in it is specific to one machine.
#
# Re-run with --re-enrol to re-enrol after a revoke or a restore: it asks only for the new
# join code and keeps the disk and space answers.

set -euo pipefail

readonly ACCOUNT=sc-data
readonly INSTALL_ROOT=/opt/sunnycloud-data
readonly CREDENTIALS_DIR="${INSTALL_ROOT}/credentials"
readonly STATE_DIR="${INSTALL_ROOT}/state"
readonly SECRETS_DIR="${INSTALL_ROOT}/secrets"
COMPOSE_SRC="$(cd "$(dirname "$0")" && pwd)"
readonly COMPOSE_SRC

# --- helpers -------------------------------------------------------------------

log()  { printf '[install] %s\n' "$*"; }
warn() { printf '[install] WARNING: %s\n' "$*" >&2; }
fail() { printf '[install] FATAL: %s\n' "$*" >&2; exit 1; }

need_root() {
  [[ "$(id -u)" -eq 0 ]] || fail "run as root (sudo $0 $*)"
}

ask() {
  local prompt="$1" var="$2" default="${3:-}"
  if [[ -n "$default" ]]; then
    printf '%s [%s]: ' "$prompt" "$default"
  else
    printf '%s: ' "$prompt"
  fi
  local answer
  IFS= read -r answer
  answer="${answer:-$default}"
  [[ -n "$answer" ]] || fail "no answer for: $prompt"
  printf -v "$var" '%s' "$answer"
}

ask_yes_no() {
  local prompt="$1" default="${2:-n}"
  printf '%s [%s]: ' "$prompt" "$default"
  local answer
  IFS= read -r answer
  answer="${answer:-$default}"
  if [[ "$answer" == y* ]] || [[ "$answer" == Y* ]]; then
    return 0
  fi
  return 1
}

# --- validation ----------------------------------------------------------------

validate_disk() {
  local path="$1"
  [[ -d "$path" ]] || fail "folder does not exist: $path"
  touch "${path}/.sunnycloud-write-test" 2>/dev/null || fail "folder is not writable: $path"
  rm -f "${path}/.sunnycloud-write-test"

  local disk_of_path disk_of_keys
  disk_of_path="$(df --output=source "$path" 2>/dev/null | tail -1)"
  disk_of_keys="$(df --output=source "$INSTALL_ROOT" 2>/dev/null | tail -1)"
  if [[ "$disk_of_path" == "$disk_of_keys" ]]; then
    fail "the file folder ($path) is on the same disk as the keys ($INSTALL_ROOT on $disk_of_keys); the key must not be on the file disk"
  fi

  local mount_source
  mount_source="$(findmnt -n -o SOURCE --target "$path" 2>/dev/null || true)"
  if [[ -z "$mount_source" ]]; then
    warn "could not determine the mount source of $path"
  fi
}

validate_space() {
  local space="$1"
  if ! [[ "$space" =~ ^[0-9]+[GgTt]$ ]]; then
    fail "space must be a number followed by G or T, e.g. 500G or 1T (got: $space)"
  fi
}

validate_url() {
  local url="$1"
  if ! [[ "$url" =~ ^https?:// ]]; then
    fail "address must start with http:// or https:// (got: $url)"
  fi
}

# --- re-enrol ------------------------------------------------------------------

re_enrol() {
  need_root "$@"
  log "Re-enrolment: keeping disk and space answers, asking only for the new join code."

  if ! id "$ACCOUNT" >/dev/null 2>&1; then
    fail "account $ACCOUNT does not exist; run a full install first"
  fi
  if [[ ! -d "$CREDENTIALS_DIR" ]]; then
    fail "credentials directory missing: $CREDENTIALS_DIR"
  fi

  local join_code
  ask "Join code from the admin page" join_code

  install -m 0600 -o "$ACCOUNT" -g "$ACCOUNT" /dev/null "${CREDENTIALS_DIR}/join_code"
  printf '%s' "$join_code" > "${CREDENTIALS_DIR}/join_code"
  chown "$ACCOUNT":"$ACCOUNT" "${CREDENTIALS_DIR}/join_code"
  chmod 0600 "${CREDENTIALS_DIR}/join_code"

  # Remove earlier enrolment files so the release starts fresh.
  rm -f "${CREDENTIALS_DIR}/data_server_id" "${CREDENTIALS_DIR}/token" "${CREDENTIALS_DIR}/token.previous"

  log "Join code stored. Restart the data server to re-enrol."
  log "  sudo -u $ACCOUNT XDG_RUNTIME_DIR=/run/user/\$(id -u $ACCOUNT) docker compose -f ${INSTALL_ROOT}/compose.yml restart api"
  exit 0
}

# --- main install --------------------------------------------------------------

main() {
  if [[ "${1:-}" == "--re-enrol" ]]; then
    re_enrol "$@"
  fi

  need_root "$@"

  log "SunnyCloud data server installer (AZ-4517, ADR-019)"
  echo ""

  # --- prerequisites ---
  command -v docker >/dev/null 2>&1 || fail "docker is not installed"
  command -v systemctl >/dev/null 2>&1 || fail "systemd is required"
  command -v newuidmap >/dev/null 2>&1 || warn "uidmap not installed (needed for rootless Docker)"

  # --- questions ---
  local blob_path space_limit main_url private_path join_code

  ask "Folder for file storage (must be on a different disk from $INSTALL_ROOT)" blob_path
  validate_disk "$blob_path"

  ask "Space limit for files (e.g. 500G or 1T)" space_limit
  validate_space "$space_limit"

  ask "Main server's web address (e.g. https://drive.zxsanny.com)" main_url
  validate_url "$main_url"

  private_path=""
  if ask_yes_no "Use a private path instead of the public address? (y/n)" "n"; then
    ask "Private path (e.g. http://192.168.0.1:8765)" private_path
    validate_url "$private_path"
  fi

  ask "Join code from the admin page" join_code

  echo ""
  log "--- Summary ---"
  log "  Account:       $ACCOUNT"
  log "  Install root:  $INSTALL_ROOT"
  log "  File storage:  $blob_path"
  log "  Space limit:   $space_limit"
  log "  Main server:   $main_url"
  if [[ -n "$private_path" ]]; then
    log "  Private path:  $private_path"
  fi
  echo ""

  if ! ask_yes_no "Proceed? (y/n)" "y"; then
    log "Aborted."
    exit 1
  fi

  # --- 1. system account -------------------------------------------------------
  log "Creating system account: $ACCOUNT"
  if id "$ACCOUNT" >/dev/null 2>&1; then
    log "  account already exists (uid $(id -u "$ACCOUNT"))"
  else
    useradd --system --create-home --home-dir "$INSTALL_ROOT" --shell /usr/sbin/nologin "$ACCOUNT"
    log "  created (uid $(id -u "$ACCOUNT"))"
  fi

  # Subordinate UID/GID for rootless Docker.
  if ! grep -q "^${ACCOUNT}:" /etc/subuid 2>/dev/null; then
    usermod --add-subuids 400000-465535 --add-subgids 400000-465535 "$ACCOUNT"
    log "  subordinate UIDs/GIDs added"
  fi

  # --- 2. directories -----------------------------------------------------------
  log "Creating directories"

  install -d -m 0750 -o "$ACCOUNT" -g "$ACCOUNT" "$INSTALL_ROOT"
  install -d -m 0700 -o "$ACCOUNT" -g "$ACCOUNT" "$CREDENTIALS_DIR"
  install -d -m 0700 -o "$ACCOUNT" -g "$ACCOUNT" "$STATE_DIR"
  install -d -m 0700 -o "$ACCOUNT" -g "$ACCOUNT" "$SECRETS_DIR"

  local data_root="${blob_path}/sunnycloud-data"
  install -d -m 0750 -o "$ACCOUNT" -g "$ACCOUNT" "$data_root"
  install -d -m 0750 -o "$ACCOUNT" -g "$ACCOUNT" "${data_root}/blobs"
  install -d -m 0750 -o "$ACCOUNT" -g "$ACCOUNT" "${data_root}/db"

  # --- 3. store the join code ---------------------------------------------------
  log "Storing join code"
  install -m 0600 -o "$ACCOUNT" -g "$ACCOUNT" /dev/null "${CREDENTIALS_DIR}/join_code"
  printf '%s' "$join_code" > "${CREDENTIALS_DIR}/join_code"
  chown "$ACCOUNT":"$ACCOUNT" "${CREDENTIALS_DIR}/join_code"
  chmod 0600 "${CREDENTIALS_DIR}/join_code"

  # --- 4. compose and env -------------------------------------------------------
  log "Placing compose project"

  cp "${COMPOSE_SRC}/compose.data-server.yml" "${INSTALL_ROOT}/compose.yml"
  chown "$ACCOUNT":"$ACCOUNT" "${INSTALL_ROOT}/compose.yml"

  local env_file="${INSTALL_ROOT}/.env"
  {
    printf '# Data server settings (generated by install.sh, %s)\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    printf 'SUNNYCLOUD_DATA_SERVER_MAIN_URL=%s\n' "$main_url"
    if [[ -n "$private_path" ]]; then
      printf 'SUNNYCLOUD_DATA_SERVER_CONNECT_URL=%s\n' "$private_path"
    fi
    printf 'SUNNYCLOUD_DATA_SERVER_SPACE=%s\n' "$space_limit"
    printf 'SUNNYCLOUD_DATA_SERVER_BLOB_PATH=%s\n' "${data_root}/blobs"
    printf 'SUNNYCLOUD_DATA_SERVER_CREDENTIALS=%s\n' "$CREDENTIALS_DIR"
    printf 'SUNNYCLOUD_DATA_SERVER_STATE=%s\n' "$STATE_DIR"
    printf 'DB_DATA_PATH=%s\n' "${data_root}/db"
    printf 'BLOB_PATH=%s\n' "${data_root}/blobs"
    printf '# Set to the same version as the main server:\n'
    printf 'SUNNYCLOUD_VERSION=\n'
    printf 'API_IMAGE_DIGEST=\n'
  } > "$env_file"
  chown "$ACCOUNT":"$ACCOUNT" "$env_file"
  chmod 0600 "$env_file"

  # Empty secret files (the release populates them from the sealed bundle).
  for secret_name in master_key master_key_file db_api_url postgres_password; do
    local secret_file="${SECRETS_DIR}/${secret_name}"
    if [[ ! -f "$secret_file" ]]; then
      install -m 0600 -o "$ACCOUNT" -g "$ACCOUNT" /dev/null "$secret_file"
    fi
  done

  # Copy the initdb script for the replication database.
  if [[ -f "${COMPOSE_SRC}/initdb-replica.sh" ]]; then
    install -d -m 0750 -o "$ACCOUNT" -g "$ACCOUNT" "${INSTALL_ROOT}/initdb.d"
    cp "${COMPOSE_SRC}/initdb-replica.sh" "${INSTALL_ROOT}/initdb.d/"
    chown "$ACCOUNT":"$ACCOUNT" "${INSTALL_ROOT}/initdb.d/initdb-replica.sh"
  fi

  # --- 5. rootless Docker -------------------------------------------------------
  log "Setting up rootless Docker for $ACCOUNT"

  local account_uid
  account_uid="$(id -u "$ACCOUNT")"

  # Enable lingering so the user's systemd runs at boot without a login (AC-4).
  loginctl enable-linger "$ACCOUNT"
  log "  lingering enabled"

  # XDG_RUNTIME_DIR for the system account.
  local runtime_dir="/run/user/${account_uid}"
  if [[ ! -d "$runtime_dir" ]]; then
    mkdir -p "$runtime_dir"
    chown "$ACCOUNT":"$ACCOUNT" "$runtime_dir"
    chmod 0700 "$runtime_dir"
  fi

  # Rootless Docker data-root on the file disk (images are large).
  local docker_data="${data_root}/docker"
  install -d -m 0750 -o "$ACCOUNT" -g "$ACCOUNT" "$docker_data"

  local docker_config
  docker_config="$(eval echo "~${ACCOUNT}")/.config/docker"
  install -d -m 0750 -o "$ACCOUNT" -g "$ACCOUNT" "$docker_config"

  printf '{\n  "data-root": "%s",\n  "storage-driver": "vfs"\n}\n' "$docker_data" \
    > "${docker_config}/daemon.json"
  chown "$ACCOUNT":"$ACCOUNT" "${docker_config}/daemon.json"

  # Install rootless Docker for the account.
  local setup_tool="/usr/share/docker.io/contrib/dockerd-rootless-setuptool.sh"
  if [[ ! -x "$setup_tool" ]]; then
    setup_tool="$(command -v dockerd-rootless-setuptool.sh 2>/dev/null || true)"
  fi

  if [[ -n "$setup_tool" ]]; then
    log "  running rootless Docker setup"
    su -s /bin/bash - "$ACCOUNT" -c \
      "PATH=/usr/share/docker.io/contrib:\$PATH XDG_RUNTIME_DIR=${runtime_dir} $setup_tool install --force" \
      || warn "rootless Docker setup returned non-zero; check if it is running"
  else
    warn "rootless Docker setup tool not found; install docker.io and retry, or set up rootless Docker manually"
  fi

  # --- 6. systemd user service for compose --------------------------------------
  log "Creating systemd user service"

  local user_systemd
  user_systemd="$(eval echo "~${ACCOUNT}")/.config/systemd/user"
  install -d -m 0750 -o "$ACCOUNT" -g "$ACCOUNT" "$user_systemd"

  cat > "${user_systemd}/sunnycloud-data.service" <<UNIT
[Unit]
Description=SunnyCloud data server (compose)
After=docker.service
Requires=docker.service
# If the file disk is not mounted, compose up fails and the service says why (AC-4).
RequiresMountsFor=${data_root}

[Service]
Type=oneshot
RemainAfterExit=yes
WorkingDirectory=${INSTALL_ROOT}
Environment=DOCKER_HOST=unix://${runtime_dir}/docker.sock
ExecStart=/usr/bin/docker compose -f ${INSTALL_ROOT}/compose.yml up -d --remove-orphans
ExecStop=/usr/bin/docker compose -f ${INSTALL_ROOT}/compose.yml down
TimeoutStartSec=180

[Install]
WantedBy=default.target
UNIT
  chown "$ACCOUNT":"$ACCOUNT" "${user_systemd}/sunnycloud-data.service"

  # Enable the service (runs at boot because of lingering).
  su -s /bin/bash - "$ACCOUNT" -c \
    "XDG_RUNTIME_DIR=${runtime_dir} systemctl --user daemon-reload && \
     XDG_RUNTIME_DIR=${runtime_dir} systemctl --user enable sunnycloud-data.service" \
    || warn "could not enable the systemd service; enable it manually"

  # --- 7. completeness check script ---------------------------------------------
  if [[ -f "${COMPOSE_SRC}/check.sh" ]]; then
    cp "${COMPOSE_SRC}/check.sh" "${INSTALL_ROOT}/check.sh"
    chown "$ACCOUNT":"$ACCOUNT" "${INSTALL_ROOT}/check.sh"
    chmod 0750 "${INSTALL_ROOT}/check.sh"
  fi

  # --- done ---------------------------------------------------------------------
  echo ""
  log "=== Installation complete ==="
  log ""
  log "Before the first start:"
  log "  1. Set SUNNYCLOUD_VERSION and API_IMAGE_DIGEST in ${env_file}"
  log "     (match the main server's current release)."
  log "  2. Pull the images:"
  log "       sudo -u $ACCOUNT DOCKER_HOST=unix://${runtime_dir}/docker.sock docker compose -f ${INSTALL_ROOT}/compose.yml pull"
  log "  3. Start:"
  log "       sudo -u $ACCOUNT XDG_RUNTIME_DIR=${runtime_dir} systemctl --user start sunnycloud-data"
  log "     or:"
  log "       sudo -u $ACCOUNT DOCKER_HOST=unix://${runtime_dir}/docker.sock docker compose -f ${INSTALL_ROOT}/compose.yml up -d"
  log ""
  log "The join code is used on the first start and removed afterwards."
  log "Run ${INSTALL_ROOT}/check.sh to verify everything is in place."
  log ""
  log "Re-enrol after a revoke or restore: $0 --re-enrol"
}

main "$@"
