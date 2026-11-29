#!/usr/bin/env bash
# Writes the secrets of deploy/vault/mvp/ into secrets-dev/ (or DEST) with the manifest's mode (AZ-4403).
# usage: scripts/dev/secrets-install.sh [--replace] [DEST]
# Default: a missing file is written; a file with the same content is left as is; a file whose content differs is
# kept and named (exit 3), so a local edit not yet stored with secrets-put.sh is never lost. --replace writes the
# store's value over a differing file and keeps the old one as <name>.before-install.
# Needs one of the age keys of .sops.yaml (default ~/.config/sops/age/keys.txt). Never prints a value.
set -euo pipefail
# shellcheck source=scripts/dev/secrets-lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/secrets-lib.sh"
require_sops

replace=0
if [ "${1:-}" = "--replace" ]; then
  replace=1
  shift
fi
dest="${1:-$MVP_SECRETS}"
umask 077
mkdir -p "$dest"
chmod 700 "$dest"
cd "$REPO_ROOT"
written=0
unchanged=0
differing=()
while read -r name mode; do
  source_file="$(vault_rel "$name")"
  [ -f "$source_file" ] || die "$source_file is missing (manifest line $name)"
  staged="$(mktemp "$dest/.$name.XXXXXX")"
  if ! sops decrypt --input-type json --output-type binary "$source_file" > "$staged" < /dev/null; then
    rm -f "$staged"
    die "$name: cannot decrypt (no matching age key on this machine?)"
  fi
  chmod "$mode" "$staged"
  if [ -f "$dest/$name" ] && cmp -s "$staged" "$dest/$name"; then
    rm -f "$staged"
    chmod "$mode" "$dest/$name"
    unchanged=$((unchanged + 1))
    continue
  fi
  if [ -f "$dest/$name" ]; then
    if [ "$replace" -eq 0 ]; then
      rm -f "$staged"
      differing+=("$name")
      continue
    fi
    cp -p "$dest/$name" "$dest/$name.before-install"
  fi
  mv "$staged" "$dest/$name"
  written=$((written + 1))
  log "installed $name"
done < <(manifest_entries)
log "secrets install: $written written, $unchanged unchanged, ${#differing[@]} differing in $dest"
if [ "${#differing[@]}" -gt 0 ]; then
  log "differs from the store, kept as is: ${differing[*]} (store a local change with secrets-put.sh, or install the store's value with --replace)"
  exit 3
fi
