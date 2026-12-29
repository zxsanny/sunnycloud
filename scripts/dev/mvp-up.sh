#!/usr/bin/env bash
# Starts the MVP stack: Postgres and Caddy in Docker, then migrate, key check, and api, worker and the two
# decoders as host processes from release binaries. Safe to run again: running parts are left alone.
# Runbook: _docs/04_deploy/mvp_runbook.md
set -euo pipefail
# shellcheck source=scripts/dev/mvp-lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/mvp-lib.sh"

# The server's own floor is blob_free_reserve; this stops a start on a nearly full disk long before it.
MIN_FREE_GIB="${MVP_MIN_FREE_GIB:-50}"

# The encrypted store (AZ-4403) fills a missing secret first; mvp-secrets.sh then creates only what neither has.
# Exit 3 means a local file differs from the store: it is kept and named, the start goes on.
if command -v sops > /dev/null && [ -f "$REPO_ROOT/deploy/vault/mvp/MANIFEST" ]; then
  "$REPO_ROOT/scripts/dev/secrets-install.sh" || [ "$?" -eq 3 ]
fi
"$REPO_ROOT/scripts/dev/mvp-secrets.sh"
load_env
require_systemd_user

free_gib=$(( $(df --output=avail -B1G "$MVP_DATA" | tail -n 1) ))
[ "$free_gib" -ge "$MIN_FREE_GIB" ] || die "only ${free_gib} GiB free on $MVP_DATA, need $MIN_FREE_GIB (MVP_MIN_FREE_GIB)"
log "free space on $MVP_DATA: ${free_gib} GiB"

# Build in the background and report every 30 s: a cold build takes minutes.
build() {
  local build_log="$MVP_RUN/build.log" started waited=0 pid status=0
  started=$(date +%s)
  (
    cd "$REPO_ROOT/src"
    export CARGO_TARGET_DIR="$MVP_TARGET" CARGO_INCREMENTAL=0 RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.100.1}"
    build_word
    exec cargo build --release --locked -p sunnycloud-server -p sunnycloud-worker -p decoder-runner -p office-runner
  ) > "$build_log" 2>&1 &
  pid=$!
  while [ -d "/proc/$pid" ]; do
    sleep 1
    waited=$((waited + 1))
    if [ $((waited % 30)) -eq 0 ]; then
      log "build running $(($(date +%s) - started)) s: $(tail -n 1 "$build_log")"
    fi
  done
  wait "$pid" || status=$?
  if [ "$status" -ne 0 ]; then
    tail -n 30 "$build_log" >&2
    die "build failed (exit $status), full log $build_log"
  fi
  log "build done in $(($(date +%s) - started)) s: $(tail -n 1 "$build_log")"
}
if [ "${MVP_SKIP_BUILD:-}" = 1 ]; then
  log "MVP_SKIP_BUILD=1: using the binaries in $BIN_DIR"
else
  build
fi
for tool in "${MEDIA_TOOLS[@]}"; do
  PATH="$SUPERVISED_PATH" command -v "$tool" > /dev/null || die "$tool is not on $SUPERVISED_PATH; the decoder refuses to start without it"
done

# The live site is a copied build under $MVP_WEB (scripts/dev/mvp-web-deploy.sh publishes one), never the checkout's
# src/web/dist, so a build in the checkout does not touch it. Until a first deploy the placeholder page is served;
# a second run of this script leaves what is published alone.
if [ -f "$MVP_WEB/current/index.html" ]; then
  log "web: serving $(readlink "$MVP_WEB/current")"
else
  log "no web build is published yet: publishing the placeholder page (scripts/dev/mvp-web-deploy.sh deploys the web app)"
  web_publish "$REPO_ROOT/deploy/mvp/web-placeholder"
fi

if is_placeholder "$MVP_SECRETS/acme_email"; then
  ACME_EMAIL_LINE=""
  log "acme_email is a placeholder: the ACME account is registered without an email"
else
  ACME_EMAIL_LINE="email $(tr -d '\r\n' < "$MVP_SECRETS/acme_email")"
fi
export ACME_EMAIL_LINE
log "ACME CA: ${ACME_CA:-Lets Encrypt STAGING (default)}"

log "starting postgres and caddy"
compose up -d --wait db caddy
# The replication admin role and its functions on an existing volume (AZ-4518, D24; a new one ran it through initdb).
log "applying the replication admin role and functions"
compose exec -T --user postgres db psql -v ON_ERROR_STOP=1 -q -U postgres -d sunnycloud \
  -f /docker-entrypoint-initdb.d/20-replication-admin.sql < /dev/null

sunnycloud="$(binary_of api)"
"$sunnycloud" migrate
"$sunnycloud" admin keycheck-init

for name in "${PROCESSES[@]}"; do
  start_process "$name"
done
wait_http "api ops" "$(ops_readyz_url "$SUNNYCLOUD_OPS_ADDR")"
wait_http "worker ops" "$(ops_readyz_url "$SUNNYCLOUD_WORKER_OPS_LISTEN")"
wait_http "public server-info" "https://$PUBLIC_HOST/api/v1/server-info" "--insecure"

for name in oidc_client_id provider_oidc_client_secret; do
  if is_placeholder "$MVP_SECRETS/$name"; then
    log "WARNING: $name is a placeholder: Google sign-in will not work until the real value is in secrets-dev/$name"
  fi
done
log "up. Status: scripts/dev/mvp-status.sh"
