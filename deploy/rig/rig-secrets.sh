#!/usr/bin/env bash
# AZ-4448: creates the secret files of the release bundle on rig that are missing; run ON rig (rig-deploy.sh init feeds it over
# ssh). Prints names and `created` / `kept` / `filled` only, never a value; never overwrites a file that has content.
#
# usage: rig-secrets.sh [--replace] [--oidc-id-file FILE] [--oidc-secret-file FILE] [--apple-key-file FILE] [--apple-key-id ID]
#        rig-secrets.sh --list
#   --oidc-id-file      FILE holds the Google OIDC client id: it is written to SUNNYCLOUD_OIDC_CLIENT_ID in the shared .env
#                       while that line is empty (the id is a plain setting, not a secret file)
#   --oidc-secret-file  FILE holds the Google OIDC client secret: it becomes secrets/provider_oidc_client_secret while that
#                       file is missing or empty
#   --apple-key-file    FILE is the .p8 key of Sign in with Apple: it becomes secrets/apple_p8, line breaks kept
#   --apple-key-id ID   the Key ID Apple shows for that key: it is written to SUNNYCLOUD_APPLE_KEY_ID in the shared .env
#                       while that line is empty (not a secret)
#   --replace           replace-published-mvp-secrets: the client secret, the Apple key and the Apple key id given here
#                       overwrite what is there (printed `replaced`); every other secret is still never overwritten
#   --list              prints the secret names, one per line, and changes nothing
# Environment: RIG_SHARED_DIR (default /azaion/sunnycloud/shared) holds .env and secrets/.
#
# Modes. The directory is 0700 (it keeps other host users out); the files are 0444, because the containers read them as
# uid 10001 (api, migrate), 10002 (worker) and 999 (postgres) and the agent on rig has no sudo to chown them: Compose file
# secrets are bind mounts that keep the host owner, so only the world-read bit lets those uids in. Each file is mounted
# only into the services that need it (deploy/compose.yml).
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

id_file="" secret_file="" apple_key="" apple_key_id="" replace=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --list) printf '%s\n' "${SECRETS[@]}"; exit 0 ;;
    --oidc-id-file) [[ $# -ge 2 ]] || die "--oidc-id-file needs a file"; id_file="$2"; shift 2 ;;
    --oidc-secret-file) [[ $# -ge 2 ]] || die "--oidc-secret-file needs a file"; secret_file="$2"; shift 2 ;;
    --apple-key-file) [[ $# -ge 2 ]] || die "--apple-key-file needs a file"; apple_key="$2"; shift 2 ;;
    --apple-key-id) [[ $# -ge 2 ]] || die "--apple-key-id needs a value"; apple_key_id="$2"; shift 2 ;;
    --replace) replace=1; shift ;;
    -h | --help) sed -n '2,/^set -euo/p' "${BASH_SOURCE[0]}" | sed '$d'; exit 0 ;;
    *) die "unknown argument $1 (see --help)" ;;
  esac
done
[[ -z "$apple_key_id" || "$apple_key_id" =~ ^[A-Z0-9]{10}$ ]] || die "--apple-key-id must be the 10-character Key ID Apple shows"
[[ "$replace" == 0 || -n "$secret_file$apple_key$apple_key_id" ]] || die "--replace needs --oidc-secret-file, --apple-key-file or --apple-key-id"

# A replacement overwrites a value the live site uses: a blank file or something that is not a key is refused before any write.
if [[ "$replace" == 1 && -n "$secret_file" ]]; then
  grep -q '[^[:space:]]' "$secret_file" || die "--oidc-secret-file holds no value: nothing was changed"
fi
if [[ "$replace" == 1 && -n "$apple_key" ]]; then
  openssl pkey -in "$apple_key" -passin pass: -noout 2>/dev/null </dev/null || die "--apple-key-file is not a readable private key: nothing was changed"
fi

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
# replace NAME GENERATOR...: the same, but overwrites content (only for a value the operator passed with --replace).
put() { write_secret keep "$@"; }
replace() { write_secret overwrite "$@"; }
write_secret() {
  local how="$1" name="$2" path="$DIR/secrets/$2"
  shift 2
  local state=created
  if [[ "$how" == overwrite && -s "$path" ]]; then
    state=replaced
  elif [[ -s "$path" || ( -e "$path" && "$1" == empty ) ]]; then
    log "kept    $name"; return 0
  elif [[ -e "$path" ]]; then
    state=filled
  fi
  tmp="$(mktemp "$DIR/secrets/.tmp.XXXXXX")"
  "$@" >"$tmp"
  chmod 0444 "$tmp"
  mv -f "$tmp" "$path"
  tmp=""
  log "$(printf "%-7s" "$state") $name"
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
given() { if [[ "$replace" == 1 ]]; then replace "$@"; else put "$@"; fi; }
if [[ -n "$secret_file" ]]; then given provider_oidc_client_secret from_file "$secret_file"; else put provider_oidc_client_secret empty; fi
# A PEM key: unlike the one-line secrets it keeps its line breaks.
if [[ -n "$apple_key" ]]; then given apple_p8 cat "$apple_key"; else put apple_p8 empty; fi
put google_drive_client_id empty
put google_drive_client_secret empty
put smtp_password empty

# set_env NAME HOW: writes NAME=$VALUE (from the environment, never an argument, never printed) into the shared .env while
# its line is empty, or always when HOW is overwrite.
set_env() {
  local name="$1" how="$2" env_file="$DIR/.env" state=filled
  [[ -f "$env_file" ]] || die "$env_file is missing: run rig-deploy.sh init first"
  if grep -Eq "^$name=.+" "$env_file"; then
    if [[ "$how" != overwrite ]]; then log "kept    $name (.env)"; return 0; fi
    state=replaced
  fi
  tmp="$(mktemp "$DIR/.env.XXXXXX")"
  NAME="$name" awk '
    index($0, ENVIRON["NAME"] "=") == 1 { print ENVIRON["NAME"] "=" ENVIRON["VALUE"]; done = 1; next }
    { print }
    END { if (!done) print ENVIRON["NAME"] "=" ENVIRON["VALUE"] }' "$env_file" >"$tmp"
  chmod 0600 "$tmp"
  mv -f "$tmp" "$env_file"
  tmp=""
  log "$(printf "%-7s" "$state") $name (.env)"
}

# The client id and the Apple key id: settings of .env, not secrets.
if [[ -n "$id_file" ]]; then VALUE="$(from_file "$id_file")" set_env SUNNYCLOUD_OIDC_CLIENT_ID keep; fi
if [[ -n "$apple_key_id" ]]; then
  how=keep
  [[ "$replace" == 1 ]] && how=overwrite
  VALUE="$apple_key_id" set_env SUNNYCLOUD_APPLE_KEY_ID "$how"
fi

if [[ ! -s "$DIR/secrets/provider_oidc_client_secret" ]]; then log "note    provider_oidc_client_secret is empty: sign-in needs the Google client secret (--oidc-secret-file)"; fi
