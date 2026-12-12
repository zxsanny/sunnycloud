#!/usr/bin/env bash
# Renders the third-party notices of one app build (owner decision D36): the licences of the Rust crates the build links
# (cargo-about over one crate graph, licences/about.toml and licences/about.hbs), then the hand-written entries of
# licences/extra/ that name APP. Every entry has the same shape: a line of `=`, the name, `Used by: ...`, a line of
# `-`, the text. Needs cargo-about (scripts/ci/install-tools.sh cargo-about). cargo-about then runs --locked --offline,
# so the result depends only on Cargo.lock and the sources; it reads the whole workspace's metadata, so every crate of
# the lock file is fetched first (a fresh runner has only the ones it built).
# usage: notices.sh APP OUT -- CARGO_ABOUT_ARGS... [-- CARGO_ABOUT_ARGS...]   (APP: web mobile desktop; the args select
#        a crate graph, e.g. -m src/mobile_backup/Cargo.toml --features uniffi --target aarch64-linux-android; an app of
#        two programs gives one group per program)
# exit: 0 written, 1 failed, 2 usage
set -euo pipefail

tag="[notices]"
fail() { echo "$tag FAILED: $*" >&2; exit 1; }
usage() { echo "usage: notices.sh APP OUT -- CARGO_ABOUT_ARGS... [-- CARGO_ABOUT_ARGS...]" >&2; exit 2; }

[ $# -ge 3 ] || usage
app="$1"
out="$2"
[ "$3" = "--" ] || usage
shift 3

# shellcheck source=scripts/licences/lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"
command -v cargo-about >/dev/null || fail "cargo-about is not on PATH (scripts/ci/install-tools.sh cargo-about)"

entries=()
while IFS= read -r file; do entries+=("$file"); done < <(extra_files "$app")
[ ${#entries[@]} -gt 0 ] || fail "no entry of licences/extra names the app '$app'"

rust="$(mktemp)"
one="$(mktemp)"
trap 'rm -f "$rust" "$one"' EXIT

# render CARGO_ABOUT_ARGS... -> appends the entries of one crate graph to $rust
render() {
  [ $# -gt 0 ] || usage
  # cargo-about resolves the manifest path against the working directory: run it from the repository root.
  (cd "$licences_root" && cargo about generate --locked --offline -c "$licences_dir/about.toml" "$@" \
    -o "$one" "$licences_dir/about.hbs")
  grep -q '^Used by: ' "$one" || fail "cargo-about listed no crate for: $*"
  cat "$one" >>"$rust"
}

(cd "$licences_root/src" && cargo fetch --locked)

group=()
for arg in "$@"; do
  if [ "$arg" = "--" ]; then
    render "${group[@]}"
    group=()
  else
    group+=("$arg")
  fi
done
render "${group[@]}"

mkdir -p "$(dirname "$out")"
{
  cat "$rust"
  for file in "${entries[@]}"; do
    title="$(extra_header "$file" title)"
    [ -n "$title" ] || fail "$file has no title"
    printf '\n==============================================================================\n%s\n' "$title"
    printf 'Used by: %s\n------------------------------------------------------------------------------\n' "$title"
    extra_text "$file"
  done
} >"$out"
echo "$tag OK: $out ($(grep -c '^Used by: ' "$out") entries, $app)"
