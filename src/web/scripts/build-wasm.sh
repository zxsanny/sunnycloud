#!/usr/bin/env bash
# Builds sync-core-wasm (BLAKE3 block hashing, roll-up, commit IDs, the upload planner) for the browser into
# src/web/wasm/pkg, and vault-core for the vault page's Worker into src/web/wasm/vault (gitignored: no binaries in git;
# only a build with WEB_VAULT_PAGE=1 uses it), and the Excel engine into src/web/wasm/excel. The Workers import the glue
# and the .wasm from there, and Vite gives them content-hashed names. Needs the pinned Rust toolchain with the wasm32-unknown-unknown target
# and wasm-pack and the wasm-bindgen CLI (scripts/ci/install-tools.sh wasm-pack wasm-bindgen), whose version must equal
# the wasm-bindgen pin of src/Cargo.lock. wasm-pack runs with `--mode no-install`: it downloads nothing itself, and
# wasm-opt is off in the crate's [package.metadata.wasm-pack] (binaryen is not pinned).
# It also writes the third-party notices of the crates that go into a build without the vault page (wasm/pkg) and with
# it (wasm/vault), plus the hand-written web entries, to rust-licences.txt in these folders (scripts/licences/notices.sh, owner decision D36): the Vite build puts them into
# third-party-licences.txt and fails without them. Needs cargo-about (scripts/ci/install-tools.sh cargo-about).
# usage: src/web/scripts/build-wasm.sh        (CARGO_TARGET_DIR is honoured)
set -euo pipefail

web_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
crate="$web_dir/../sync-core-wasm"
pkg="$web_dir/wasm/pkg"
vault_pkg="$web_dir/wasm/vault"
excel_pkg="$web_dir/wasm/excel"
tag="[build-wasm]"
excel_crates=(-m src/excel/Cargo.toml --features wasm --target wasm32-unknown-unknown)

command -v wasm-pack >/dev/null || { echo "$tag FAILED: wasm-pack is not installed (scripts/ci/install-tools.sh wasm-pack)" >&2; exit 1; }
command -v wasm-bindgen >/dev/null || { echo "$tag FAILED: wasm-bindgen is not installed (scripts/ci/install-tools.sh wasm-bindgen)" >&2; exit 1; }
command -v cargo-about >/dev/null || { echo "$tag FAILED: cargo-about is not installed (scripts/ci/install-tools.sh cargo-about)" >&2; exit 1; }

pinned="$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[^0-9.]/, "", $0); print; exit }' "$web_dir/../Cargo.lock")"
installed="$(wasm-bindgen --version)"
echo "$tag wasm-bindgen pin of src/Cargo.lock: $pinned; on PATH: $installed"
[ "$installed" = "wasm-bindgen $pinned" ] || { echo "$tag FAILED: the wasm-bindgen CLI must be $pinned (scripts/ci/install-tools.sh wasm-bindgen)" >&2; exit 1; }

rm -rf "$pkg"
wasm-pack build "$crate" --mode no-install --target web --release --out-dir "$pkg" --out-name sync_core_wasm -- --locked

for export in "function hash_block" "function rollup" "function new_commit_id" "function block_size" "function name_problem" "function entry_name_problem" "class UploadPlanner"; do
  grep -q "export $export" "$pkg/sync_core_wasm.d.ts" || { echo "$tag FAILED: package lacks export $export" >&2; exit 1; }
done
bash "$web_dir/../../scripts/licences/notices.sh" web "$pkg/rust-licences.txt" -- \
  -m src/sync-core-wasm/Cargo.toml --target wasm32-unknown-unknown -- "${excel_crates[@]}"
echo "$tag OK: $pkg ($(wc -c <"$pkg/sync_core_wasm_bg.wasm") bytes of wasm)"

# vault-core is a plain library for the apps that link it, so the crate type of the browser module is given here.
rm -rf "$vault_pkg"
target_dir="${CARGO_TARGET_DIR:-$web_dir/../target}"
(cd "$web_dir/.." && cargo rustc -p vault-core --lib --locked --release --target wasm32-unknown-unknown \
  --features wasm --crate-type cdylib)
wasm-bindgen --target web --out-dir "$vault_pkg" "$target_dir/wasm32-unknown-unknown/release/vault_core.wasm"
bash "$web_dir/../../scripts/licences/notices.sh" web "$vault_pkg/rust-licences.txt" -- \
  -m src/sync-core-wasm/Cargo.toml --target wasm32-unknown-unknown -- \
  -m src/vault-core/Cargo.toml --features wasm --target wasm32-unknown-unknown -- "${excel_crates[@]}"
echo "$tag OK: $vault_pkg ($(wc -c <"$vault_pkg/vault_core_bg.wasm") bytes of wasm)"

# The Excel engine: the crate the Office process runs, so that both make the same workbook of the same edits.
rm -rf "$excel_pkg"
(cd "$web_dir/.." && cargo rustc -p sunnycloud-excel --lib --locked --profile excel-page \
  --target wasm32-unknown-unknown --features wasm --crate-type cdylib)
wasm-bindgen --target web --out-dir "$excel_pkg" \
  "$target_dir/wasm32-unknown-unknown/excel-page/sunnycloud_excel.wasm"
echo "$tag OK: $excel_pkg ($(wc -c <"$excel_pkg/sunnycloud_excel_bg.wasm") bytes of wasm)"
