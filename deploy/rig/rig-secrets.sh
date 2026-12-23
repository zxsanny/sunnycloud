#!/usr/bin/env bash
# AZ-4448: creates the secret files of the release bundle on rig that are missing; run ON rig (rig-deploy.sh init feeds it over
# ssh). Prints names and `created` / `kept` / `filled` only, never a value; never overwrites a file that has content.
#
# usage: rig-secrets.sh [--oidc-id-file FILE] [--oidc-secret-file FILE] [--apple-key-file FILE] | --list
#   --oidc-id-file      FILE holds the Google OIDC client id: it is written to SUNNYCLOUD_OIDC_CLIENT_ID in the shared .env
#                       while that line is empty (the id is a plain setting, not a secret file)
#   --oidc-secret-file  FILE holds the Google OIDC client secret: it becomes secrets/provider_oidc_client_secret while that
#                       file is missing or empty
#   --list              prints the secret names, one per line, and changes nothing
# Environment: RIG_SHARED_DIR (default /azaion/sunnycloud/shared) holds .env and secrets/.
#
# Modes. The directory is 0700 (it keeps other host users out); the files are 0444, because the containers read them as
# uid 10001 (api, migrate), 10002 (worker) and 999 (postgres) and the agent on rig has no sudo to chown them: Compose file
# secrets are bind mounts that keep the host owner, so only the world-read bit lets those uids in. Each file is mounted
# only into the services that need it (deploy/compose.yml).
# --apple-key-file FILE is the .p8 key of Sign in with Apple: it becomes secrets/apple_p8, line breaks kept.
# The empty files (setup_token, provider_github_client_secret, apple_p8, google_drive_client_id, google_drive_client_secret,
# smtp_password) are valid: the server counts an empty secret file as absent. The two Google Drive files are filled by hand
# (_docs/04_deploy/google_drive_import_setup.md step 7); until both hold a value the import is off. smtp_password is filled by
# hand too (_docs/04_deploy/share_mail_setup.md); while it is empty the server sends no mail.
set -euo pipefail

SECRETS=(master_key master_key_file db_api_url db_migrator_url postgres_password worker_api_token share_grant_key setup_token
  provider_github_client_secret provider_oidc_client_secret apple_p8 google_drive_client_id google_drive_client_secret
  smtp_password)

log() { printf '%s\n' "$*"; }
die() { printf 'rig-secrets: %s\n' "$*" >&2; exit 1; }

id_file="" secret_file="" apple_key=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --list) printf '%s\n' "${SECRETS[@]}"; exit 0 ;;
    --oidc-id-file) [[ $# -ge 2 ]] || die "--oidc-id-file needs a file"; id_file="$2"; shift 2 ;;
    --oidc-secret-file) [[ $# -ge 2 ]] || die "--oidc-secret-file needs a file"; secret_file="$2"; shift 2 ;;
    --apple-key-file) [[ $# -ge 2 ]] || die "--apple-key-file needs a file"; apple_key="$2"; shift 2 ;;
    -h | --help) sed -n '2,/^set -euo/p' "${BASH_SOURCE[0]}" | sed '$d'; exit 0 ;;
    *) die "unknown argument $1 (see --help)" ;;
  esac
done

DIR="${RIG_SHARED_DIR:-/azaion/sunnycloud/shared}"
[[ "$DIR" == /* ]] || die "RIG_SHARED_DIR must be an absolute path"
for f in "$id_file" "$secret_file" "$apple_key"; do
  [[ -z "$f" || -s "$f" ]] || die "a file passed as an argument is missing or empty: $f"
done

umask 077
mkdir -p "$DIR/secrets"
chmod 700 "$DIR/secrets"
tmp=""
trap '[[ -z "$tmp" ]] || rm -f "$tmp"' EXIT

hex() { printf '%s' "$(openssl rand -hex "$1")"; }
text() { printf '%s' "$1"; }
empty() { :; }
from_file() { tr -d '\r\n' <"$1"; }
# A database URL for role $1 with a fresh random password; the init script of the db container takes the role passwords from
# the two URL files (deploy/postgres/initdb.d/10-roles.sh), so a password lives in exactly one place.
db_url() { printf 'postgres://%s:%s@db:5432/sunnycloud' "$1" "$(openssl rand -hex 24)"; }

# put NAME GENERATOR...: writes secrets/NAME from the generator's output unless it exists with content; an existing empty
# file is filled only by a generator that is not `empty` (an empty placeholder waits for a value).
put() {
  local name="$1" path="$DIR/secrets/$1"
  shift
  if [[ -s "$path" || ( -e "$path" && "$1" == empty ) ]]; then log "kept    $name"; return 0; fi
  local state=created
  [[ -e "$path" ]] && state=filled
  tmp="$(mktemp "$DIR/secrets/.tmp.XXXXXX")"
  "$@" >"$tmp"
  chmod 0444 "$tmp"
  mv -f "$tmp" "$path"
  tmp=""
  log "$state $name"
}

put master_key openssl rand 32
# The key table's `master_key_file` is a secret whose text is the PATH of the key file as the api container sees it.
put master_key_file text /run/secrets/master_key
put postgres_password hex 24
put db_migrator_url db_url sunnycloud_migrator
put db_api_url db_url sunnycloud
put worker_api_token hex 24
# Read as UTF-8 text, at least 32 bytes: 64 hex characters.
put share_grant_key hex 32
put setup_token empty
put provider_github_client_secret empty
if [[ -n "$secret_file" ]]; then put provider_oidc_client_secret from_file "$secret_file"; else put provider_oidc_client_secret empty; fi
# A PEM key: unlike the one-line secrets it keeps its line breaks.
if [[ -n "$apple_key" ]]; then put apple_p8 cat "$apple_key"; else put apple_p8 empty; fi
put google_drive_client_id empty
put google_drive_client_secret empty
put smtp_password empty

# The client id: a setting of .env, filled once from the file while its line is empty.
if [[ -n "$id_file" ]]; then
  env_file="$DIR/.env"
  [[ -f "$env_file" ]] || die "$env_file is missing: run rig-deploy.sh init first"
  if grep -Eq '^SUNNYCLOUD_OIDC_CLIENT_ID=.+' "$env_file"; then
    log "kept    SUNNYCLOUD_OIDC_CLIENT_ID (.env)"
  else
    tmp="$(mktemp "$DIR/.env.XXXXXX")"
    # The value goes through the environment of awk only: never an argument, never printed.
    ID="$(from_file "$id_file")" awk '
      /^SUNNYCLOUD_OIDC_CLIENT_ID=/ { print "SUNNYCLOUD_OIDC_CLIENT_ID=" ENVIRON["ID"]; done = 1; next }
      { print }
      END { if (!done) print "SUNNYCLOUD_OIDC_CLIENT_ID=" ENVIRON["ID"] }' "$env_file" >"$tmp"
    chmod 0600 "$tmp"
    mv -f "$tmp" "$env_file"
    tmp=""
    log "filled  SUNNYCLOUD_OIDC_CLIENT_ID (.env)"
  fi
fi

if [[ ! -s "$DIR/secrets/provider_oidc_client_secret" ]]; then log "note    provider_oidc_client_secret is empty: sign-in needs the Google client secret (--oidc-secret-file)"; fi
