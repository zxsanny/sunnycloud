#!/usr/bin/env bash
# Encrypts secrets-dev/<name> into deploy/vault/mvp/<name>.sops for the recipients of .sops.yaml (AZ-4403).
# usage: scripts/dev/secrets-put.sh NAME...   (each NAME must be a line of deploy/vault/mvp/MANIFEST)
# The plain file stays where it is; the encrypted copy is checked to decrypt back to the same bytes before it is kept.
set -euo pipefail
# shellcheck source=scripts/dev/secrets-lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/secrets-lib.sh"
require_sops

[ "$#" -ge 1 ] || die "usage: secrets-put.sh NAME..."
cd "$REPO_ROOT"
for name in "$@"; do
  manifest_entries | awk -v n="$name" '$1 == n { found = 1 } END { exit !found }' \
    || die "$name is not in $VAULT_MANIFEST"
  plain="$MVP_SECRETS/$name"
  [ -f "$plain" ] || die "$plain is missing"
  target="$(vault_rel "$name")"
  staged="$(mktemp "$VAULT_DIR/.$name.XXXXXX")"
  trap 'rm -f "$staged"' EXIT
  sops encrypt --input-type binary --output-type json --filename-override "$target" "$plain" > "$staged" < /dev/null
  if ! sops decrypt --input-type json --output-type binary "$staged" < /dev/null | cmp -s - "$plain"; then
    die "$name: the encrypted copy does not decrypt to the same bytes; nothing kept"
  fi
  mv "$staged" "$target"
  chmod 644 "$target"
  trap - EXIT
  log "stored $target"
done
