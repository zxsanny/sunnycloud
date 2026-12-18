#!/usr/bin/env bash
# Completeness check for a SunnyCloud data server installation (AZ-4517 AC-5).
# Run as the data server's account (sc-data) or as root.
# Lists every missing item and exits 0 only when nothing is missing.

set -euo pipefail

readonly INSTALL_ROOT=/opt/sunnycloud-data
readonly CREDENTIALS_DIR="${INSTALL_ROOT}/credentials"
readonly STATE_DIR="${INSTALL_ROOT}/state"
readonly SECRETS_DIR="${INSTALL_ROOT}/secrets"
readonly ENV_FILE="${INSTALL_ROOT}/.env"

missing=()
warn_items=()

check_file() {
  local path="$1" label="$2" required="${3:-true}"
  if [[ ! -f "$path" ]]; then
    if [[ "$required" == "true" ]]; then
      missing+=("$label ($path)")
    else
      warn_items+=("$label ($path) — optional, not present")
    fi
    return 1
  fi
  if [[ ! -s "$path" ]]; then
    if [[ "$required" == "true" ]]; then
      missing+=("$label ($path) — file exists but is empty")
    fi
    return 1
  fi
  return 0
}

check_dir() {
  local path="$1" label="$2"
  if [[ ! -d "$path" ]]; then
    missing+=("$label ($path)")
    return 1
  fi
  return 0
}

# --- account ---
if ! id sc-data >/dev/null 2>&1; then
  missing+=("system account sc-data")
fi

# --- directories ---
check_dir "$INSTALL_ROOT"    "install root"
check_dir "$CREDENTIALS_DIR" "credentials directory"
check_dir "$STATE_DIR"       "state directory"
check_dir "$SECRETS_DIR"     "secrets directory"

# --- compose ---
check_file "${INSTALL_ROOT}/compose.yml" "compose file"
check_file "$ENV_FILE"                   ".env file"

# --- .env completeness ---
if [[ -f "$ENV_FILE" ]]; then
  for key in SUNNYCLOUD_VERSION API_IMAGE_DIGEST SUNNYCLOUD_DATA_SERVER_MAIN_URL \
             SUNNYCLOUD_DATA_SERVER_SPACE BLOB_PATH DB_DATA_PATH; do
    local_val="$(grep "^${key}=" "$ENV_FILE" 2>/dev/null | head -1 | cut -d= -f2-)"
    if [[ -z "${local_val:-}" ]]; then
      missing+=("setting ${key} in .env")
    fi
  done
fi

# --- credentials ---
check_file "${CREDENTIALS_DIR}/recipient_seed" "key pair seed (created at enrolment)" "false"

if [[ -f "${CREDENTIALS_DIR}/data_server_id" ]] && [[ -s "${CREDENTIALS_DIR}/data_server_id" ]]; then
  : # enrolled
else
  if [[ -f "${CREDENTIALS_DIR}/join_code" ]] && [[ -s "${CREDENTIALS_DIR}/join_code" ]]; then
    warn_items+=("not yet enrolled (join code present, waiting for first start)")
  else
    missing+=("enrolment: no data_server_id and no join_code in $CREDENTIALS_DIR")
  fi
fi

check_file "${CREDENTIALS_DIR}/token" "data server token (created at enrolment)" "false"

# --- secrets (populated from sealed bundle after enrolment) ---
check_file "${SECRETS_DIR}/master_key"      "master key (received from sealed bundle)"      "false"
check_file "${SECRETS_DIR}/master_key_file"  "master key check file"                         "false"
check_file "${SECRETS_DIR}/db_api_url"       "database connection URL"                       "false"
check_file "${SECRETS_DIR}/postgres_password" "database password"                            "false"

# --- storage ---
if [[ -f "$ENV_FILE" ]]; then
  blob_path="$(grep "^BLOB_PATH=" "$ENV_FILE" 2>/dev/null | head -1 | cut -d= -f2-)"
  if [[ -n "${blob_path:-}" ]]; then
    if [[ ! -d "$blob_path" ]]; then
      missing+=("blob storage directory ($blob_path)")
    fi
    mount_point="$(findmnt -n -o TARGET --target "$blob_path" 2>/dev/null || true)"
    if [[ -z "$mount_point" ]] || [[ "$mount_point" == "/" ]]; then
      warn_items+=("blob path $blob_path is on the root filesystem (expected a separate disk)")
    fi
  fi

  db_path="$(grep "^DB_DATA_PATH=" "$ENV_FILE" 2>/dev/null | head -1 | cut -d= -f2-)"
  if [[ -n "${db_path:-}" ]] && [[ ! -d "$db_path" ]]; then
    missing+=("database directory ($db_path)")
  fi
fi

# --- rootless Docker ---
sc_data_uid="$(id -u sc-data 2>/dev/null || echo "")"
if [[ -n "$sc_data_uid" ]]; then
  local_sock="/run/user/${sc_data_uid}/docker.sock"
  if [[ ! -S "$local_sock" ]]; then
    missing+=("rootless Docker socket ($local_sock) — is rootless Docker running for sc-data?")
  fi
fi

# --- systemd service ---
if [[ -n "$sc_data_uid" ]]; then
  service_file="$(eval echo "~sc-data")/.config/systemd/user/sunnycloud-data.service"
  if [[ ! -f "$service_file" ]]; then
    missing+=("systemd user service (sunnycloud-data.service)")
  fi
  if ! loginctl show-user sc-data 2>/dev/null | grep -q "Linger=yes"; then
    missing+=("systemd lingering for sc-data (loginctl enable-linger sc-data)")
  fi
fi

# --- release version match ---
if [[ -f "$ENV_FILE" ]]; then
  local_version="$(grep "^SUNNYCLOUD_VERSION=" "$ENV_FILE" 2>/dev/null | head -1 | cut -d= -f2-)"
  if [[ -z "${local_version:-}" ]]; then
    missing+=("SUNNYCLOUD_VERSION not set in .env")
  fi
fi

# --- report ---
echo ""
echo "=== SunnyCloud data server completeness check ==="
echo ""

if [[ ${#warn_items[@]} -gt 0 ]]; then
  echo "Warnings:"
  for item in "${warn_items[@]}"; do
    echo "  - $item"
  done
  echo ""
fi

if [[ ${#missing[@]} -eq 0 ]]; then
  echo "PASS: everything is in place."
  exit 0
else
  echo "MISSING (${#missing[@]} items):"
  for item in "${missing[@]}"; do
    echo "  - $item"
  done
  echo ""
  echo "FAIL: the items above must be resolved before the data server can take over."
  exit 1
fi
