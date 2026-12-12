#!/usr/bin/env bash
# The settings window has no network and draws in software (AC-48, ST-15-2; ADR 012; AZ-3910 AC-1): lists every crate
# `sunnycloud-settings` links on Linux and on Windows (the full resolved tree, normal and build edges, so a client
# pulled in under another crate's name still shows) and fails when an HTTP client or a GPU renderer is among them.
# It also fails when the list lacks Slint's software renderer, so an empty or wrong listing cannot pass.
# The release profile (`settings`) changes how the crates are built, not which ones: the tree is the same.
# usage: desktop-check-settings-deps.sh
# SRC_DIR overrides the workspace directory (a seeded run adds a forbidden crate in a copy).
# Exit code: 0 when clean, 1 when a forbidden crate is linked or the listing is wrong.
set -euo pipefail

tag="[desktop-check-settings-deps]"
fail() { echo "$tag FAILED: $*" >&2; exit 1; }
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "${SRC_DIR:-$here/../../src}"

# Crate names, matched exactly. `tiny-skia` is a software path rasteriser, not Skia, and stays allowed.
forbidden=(
  reqwest hyper hyper-util ureq isahc surf attohttpc curl curl-sys minreq http-req ehttp awc
  femtovg i-slint-renderer-femtovg skia-safe skia-bindings i-slint-renderer-skia
)
found=0
for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
  echo "$tag cargo tree --target $target"
  tree="$(cargo tree --locked -p sunnycloud-settings --target "$target" --edges normal,build --prefix none)"
  names="$(awk '{print $1}' <<<"$tree" | sort -u)"
  echo "$tag $target links $(wc -l <<<"$names") crates"
  grep -qx 'i-slint-renderer-software' <<<"$names" || fail "$target: Slint's software renderer is not in the linked crates"
  for crate in "${forbidden[@]}"; do
    if grep -qx -- "$crate" <<<"$names"; then
      echo "$tag $target links $crate, through:" >&2
      cargo tree --locked -p sunnycloud-settings --target "$target" --edges normal,build -i "$crate" >&2
      found=1
    fi
  done
done
[ "$found" -eq 0 ] || fail "the settings window links an HTTP client or a GPU renderer (ST-15-2, ADR 012)"
echo "$tag OK: no HTTP client and no GPU renderer on Linux or Windows"
