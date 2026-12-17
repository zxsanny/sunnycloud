#!/usr/bin/env bash
# Binding drift gate (E-27/c18, AZ-4002 AC-3; Swift: E-28/c03, AZ-3975 AC-3): regenerates the UniFFI Kotlin and
# Swift bindings of `mobile_backup` (uniffi 0.32.2, library mode from the freshly built host cdylib, no formatter, so
# the output is deterministic) and fails when they differ from the committed ones in
# src/mobile/android/app/src/main/kotlin/uniffi/ and src/mobile/ios/MobileBackup/Sources/MobileBackup/. The library of the
# v1.2 app (`mobile_vault`, AZ-4025) adds the Kotlin of the vault in src/mobile/android/app/src/vault/kotlin/uniffi/, and
# the Kotlin of both libraries must be the same otherwise. The Swift of the vault comes with the iOS vault.
# The bindings are generated code: change the Rust surface, then run `mobile-check-bindings.sh --update` and commit.
# usage: mobile-check-bindings.sh [--update]
# BINDINGS_DIR, VAULT_BINDINGS_DIR and SWIFT_BINDINGS_DIR override the committed directories and SRC_DIR the workspace (the
# seeded-failure tests).
set -euo pipefail

tag="[mobile-check-bindings]"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/mobile-common.sh"

update=0
case "${1:-}" in
  "") ;;
  --update) update=1 ;;
  *) fail "usage: mobile-check-bindings.sh [--update]" ;;
esac
committed="${BINDINGS_DIR:-$bindings_dir}"
committed_vault="${VAULT_BINDINGS_DIR:-$vault_bindings_dir}"
committed_swift="${SWIFT_BINDINGS_DIR:-$swift_bindings_dir}"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

echo "$tag step 1/3: host cdylibs and the pinned uniffi-bindgen binary (feature uniffi-cli)"
cd "$cargo_dir"
cargo build -v --locked -p mobile_backup -p mobile_vault --features mobile_backup/uniffi-cli,mobile_vault/uniffi
target_dir="$(cargo_target_dir)"

echo "$tag step 2/3: generate the Kotlin and Swift bindings"
library="$target_dir/debug/$library_file"
[ -f "$library" ] || library="$target_dir/debug/libmobile_backup.dylib"
# The Kotlin loads the library by the file's name, and in the app both have the same one.
vault_library="$work/library/$(basename "$library")"
mkdir "$work/library"
cp "$target_dir/debug/$(basename "${library/mobile_backup/mobile_vault}")" "$vault_library"
"$target_dir/debug/uniffi-bindgen" generate --library "$library" --language kotlin --out-dir "$work/generated" \
  --no-format
[ -d "$work/generated/uniffi" ] || fail "uniffi-bindgen produced no uniffi/ directory"
"$target_dir/debug/uniffi-bindgen" generate --library "$vault_library" --language kotlin --out-dir "$work/v1.2" \
  --no-format
mkdir "$work/vault"
mv "$work/v1.2/uniffi/mobile_vault" "$work/v1.2/uniffi/vault_core" "$work/vault/"
diff -r "$work/generated/uniffi" "$work/v1.2/uniffi" || fail "the two libraries give different Kotlin for the backup"
"$target_dir/debug/uniffi-bindgen" generate --library "$library" --language swift --out-dir "$work/swift" --no-format
mkdir "$work/swift-sources"
cp "$work"/swift/*.swift "$work/swift-sources/"
find "$work/generated" "$work/vault" "$work/swift-sources" -type f | sort

if [ "$update" = 1 ]; then
  echo "$tag step 3/3: --update, replacing $committed, $committed_vault and $committed_swift"
  rm -rf "$committed" "$committed_vault" "$committed_swift"
  mkdir -p "$(dirname "$committed")" "$(dirname "$committed_vault")" "$(dirname "$committed_swift")"
  cp -r "$work/generated/uniffi" "$committed"
  cp -r "$work/vault" "$committed_vault"
  cp -r "$work/swift-sources" "$committed_swift"
  echo "$tag OK: bindings updated; commit them"
  exit 0
fi

echo "$tag step 3/3: diff of the committed bindings against the generated ones"
drift=0
check() { # COMMITTED GENERATED
  [ -d "$1" ] || fail "$1 does not exist; run mobile-check-bindings.sh --update"
  diff -ru "$1" "$2" || drift=1
}
check "$committed" "$work/generated/uniffi"
check "$committed_vault" "$work/vault"
check "$committed_swift" "$work/swift-sources"
[ "$drift" = 0 ] ||
  fail "the committed bindings differ from the Rust surface; run scripts/ci/mobile-check-bindings.sh --update and commit"
echo "$tag OK: the committed Kotlin and Swift bindings match the Rust surface"
