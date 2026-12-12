#!/usr/bin/env bash
# Checks the notices file of a built app (owner decision D36): it holds at least one generated Rust entry, and the
# first text line of every hand-written entry of licences/extra/ that names APP. Run by the web job on the production
# build and by the APK check on the asset inside the APK.
# usage: check-notices.sh APP FILE   (APP: web mobile desktop)
# exit: 0 complete, 1 an entry is missing (each one is named), 2 usage
set -euo pipefail

tag="[check-notices]"
[ $# -eq 2 ] || { echo "usage: check-notices.sh APP FILE" >&2; exit 2; }
app="$1"
file="$2"

# shellcheck source=scripts/licences/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

[ -s "$file" ] || { echo "$tag FAILED: $file is missing or empty" >&2; exit 1; }

missing=0
if ! grep -q '^Used by: ' "$file"; then
  echo "$tag FAILED: $file has no generated entry (no 'Used by:' line)" >&2
  missing=1
fi
checked=0
while IFS= read -r entry; do
  # awk reads to the end: stopping at the first line would break the pipe, and pipefail would fail the check at random.
  line="$(extra_text "$entry" | awk 'NF && !seen { print; seen = 1 }')"
  if [ -z "$line" ]; then
    echo "$tag FAILED: $entry has no text" >&2
    missing=1
  elif ! grep -qF -- "$line" "$file"; then
    echo "$tag FAILED: $file lacks the entry '$(extra_header "$entry" title)' ($entry)" >&2
    missing=1
  fi
  checked=$((checked + 1))
done < <(extra_files "$app")
[ "$checked" -gt 0 ] || { echo "$tag FAILED: no entry of licences/extra names the app '$app'" >&2; exit 1; }
[ "$missing" -eq 0 ] || exit 1
echo "$tag OK: $file ($checked hand-written entries of $app, generated entries present)"
