#!/usr/bin/env bash
# Deploys the web app to the live MVP site (https://drive.zxsanny.com): builds src/web in a temporary folder and
# publishes it as the next release of the MVP web folder, switching `current` with one rename (AZ-4443). No restart:
# Caddy serves MVP_DATA/web/current. A build made in the checkout (`bun run build`, web-ci.sh) never reaches the site.
# usage: scripts/dev/mvp-web-deploy.sh                 build the checkout's src/web, then publish it
#        scripts/dev/mvp-web-deploy.sh --from <dir>    publish a finished build (a folder with index.html) without building;
#                                                      also the rollback: --from MVP_DATA/web/releases/<older stamp>
# Needs for the build: bun, Node >= 22, wasm-pack and the wasm-bindgen CLI (scripts/ci/install-tools.sh), as web-ci.sh.
# Runbook: _docs/04_deploy/mvp_runbook.md
set -euo pipefail
# shellcheck source=scripts/dev/mvp-lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/mvp-lib.sh"

case "${1:-}" in
  "") from="" ;;
  --from) [ "$#" -eq 2 ] || die "usage: $0 [--from <build folder>]"; from="$2" ;;
  *) die "usage: $0 [--from <build folder>]" ;;
esac

if [ -z "$from" ]; then
  for tool in bun node wasm-pack wasm-bindgen cargo-about cargo; do
    command -v "$tool" > /dev/null || die "$tool is not on PATH (scripts/ci/install-tools.sh bun wasm-pack wasm-bindgen cargo-about)"
  done
  from="$(mktemp -d)"
  trap 'rm -rf "$from"' EXIT
  cd "$REPO_ROOT/src/web"
  log "web: bun install --frozen-lockfile"
  bun install --frozen-lockfile
  log "web: sync-core-wasm for the browser"
  bun run build:wasm
  log "web: production build into $from"
  node node_modules/vite/bin/vite.js build --outDir "$from" --emptyOutDir
fi

web_publish "$from"
log "web deployed. Check: curl -s -o /dev/null -w '%{http_code}\n' https://${PUBLIC_HOST:-drive.zxsanny.com}/"
