#!/usr/bin/env bash
# Builds sync-core-wasm (BLAKE3 block hashing, roll-up, commit IDs, the upload planner) for the browser into
# src/web/wasm/pkg (gitignored: no binaries in git). The transfer Worker imports the glue and the .wasm from there,
# and Vite gives both content-hashed names. Needs the pinned Rust toolchain with the wasm32-unknown-unknown target
# and wasm-pack and the wasm-bindgen CLI (scripts/ci/install-tools.sh wasm-pack wasm-bindgen), whose version must equal
# the wasm-bindgen pin of src/Cargo.lock. wasm-pack runs with `--mode no-install`: it downloads nothing itself, and
# wasm-opt is off in the crate's [package.metadata.wasm-pack] (binaryen is not pinned).
# It also writes the third-party notices of the crates the WASM links, plus the hand-written web entries, to
# wasm/pkg/rust-licences.txt (scripts/licences/notices.sh, owner decision D36): the Vite build puts them into
# third-party-licences.txt and fails without them. Needs cargo-about (scripts/ci/install-tools.sh cargo-about).
# usage: src/web/scripts/build-wasm.sh        (CARGO_TARGET_DIR is honoured)
set -euo pipefail

web_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
crate="$web_dir/../sync-core-wasm"
pkg="$web_dir/wasm/pkg"
tag="[build-wasm]"

command -v wasm-pack >/dev/null || { echo "$tag FAILED: wasm-pack is not installed (scripts/ci/install-tools.sh wasm-pack)" >&2; exit 1; }
command -v wasm-bindgen >/dev/null || { echo "$tag FAILED: wasm-bindgen is not installed (scripts/ci/install-tools.sh wasm-bindgen)" >&2; exit 1; }
command -v cargo-about >/dev/null || { echo "$tag FAILED: cargo-about is not installed (scripts/ci/install-tools.sh cargo-about)" >&2; exit 1; }

pinned="$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[^0-9.]/, "", $0); print; exit }' "$web_dir/../Cargo.lock")"
installed="$(wasm-bindgen --version)"
echo "$tag wasm-bindgen pin of src/Cargo.lock: $pinned; on PATH: $installed"
[ "$installed" = "wasm-bindgen $pinned" ] || { echo "$tag FAILED: the wasm-bindgen CLI must be $pinned (scripts/ci/install-tools.sh wasm-bindgen)" >&2; exit 1; }

rm -rf "$pkg"
wasm-pack build "$crate" --mode no-install --target web --release --out-dir "$pkg" --out-name sync_core_wasm -- --locked

for export in "function hash_block" "function rollup" "function new_commit_id" "function block_size" "class UploadPlanner"; do
  grep -q "export $export" "$pkg/sync_core_wasm.d.ts" || { echo "$tag FAILED: package lacks export $export" >&2; exit 1; }
done
bash "$web_dir/../../scripts/licences/notices.sh" web "$pkg/rust-licences.txt" -- \
  -m src/sync-core-wasm/Cargo.toml --target wasm32-unknown-unknown
echo "$tag OK: $pkg ($(wc -c <"$pkg/sync_core_wasm_bg.wasm") bytes of wasm)"
