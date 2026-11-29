#!/usr/bin/env bash
# Re-encrypts every file of deploy/vault/mvp/ for the recipients now in .sops.yaml (after adding or removing a key).
# usage: scripts/dev/secrets-rekey.sh       needs one of the current keys; after removing a key, rotate the values too
set -euo pipefail
# shellcheck source=scripts/dev/secrets-lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/secrets-lib.sh"
require_sops

cd "$REPO_ROOT"
while read -r name _mode; do
  sops updatekeys --yes --input-type json "$(vault_rel "$name")" < /dev/null
done < <(manifest_entries)
log "rekeyed; run scripts/dev/secrets-check.sh and commit"
