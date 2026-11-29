#!/usr/bin/env bash
# Shared part of the secrets-*.sh scripts (AZ-4403): the encrypted store deploy/vault/mvp/ and its manifest.
# Source it; do not run it. Never prints a secret value.
# shellcheck source=scripts/dev/mvp-lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/mvp-lib.sh"

VAULT_DIR="$REPO_ROOT/deploy/vault/mvp"
VAULT_MANIFEST="$VAULT_DIR/MANIFEST"

# The scripts that encrypt or decrypt call this; secrets-check.sh needs no key and no sops.
require_sops() { command -v sops > /dev/null || die "sops is not on PATH (the owner's machines have it in ~/.local/bin)"; }

# Prints "name mode" for every manifest line.
manifest_entries() {
  awk '!/^[[:space:]]*#/ && NF >= 2 { print $1, $2 }' "$VAULT_MANIFEST"
}

# The store's path of a secret, relative to the repository root (the form .sops.yaml's path_regex matches).
vault_rel() { printf 'deploy/vault/mvp/%s.sops' "$1"; }
