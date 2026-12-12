#!/usr/bin/env bash
# Builds the Rust library of the iOS app (E-28/c03, AZ-3975 AC-1): `mobile_backup` with feature `uniffi` (sync-core
# included) as a static library for the iPhone and the simulator, release profile, locked; the headers of the Swift
# bindings; and both in MobileBackupFFI.xcframework inside the Swift package src/mobile/ios/MobileBackup (gitignored
# build output). The Swift bindings themselves are committed (mobile-check-bindings.sh keeps them current).
# Needs macOS with Xcode; elsewhere it prints NOT-RUN(H-IOS) and nothing that reads as a pass.
# usage: ios-build-native.sh
set -euo pipefail

tag="[ios-build-native]"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/mobile-common.sh"
if [ "$(uname -s)" != Darwin ]; then
  echo "$tag NOT-RUN(H-IOS): the iOS libraries need macOS with Xcode"
  exit 0
fi

echo "$tag step 1/4: toolchain (deployment target $IOS_DEPLOYMENT_TARGET)"
cd "$cargo_dir"
rustc --version
xcodebuild -version
rustup target add "${IOS_TARGETS[@]}"
export IPHONEOS_DEPLOYMENT_TARGET="$IOS_DEPLOYMENT_TARGET"
target_dir="$cargo_dir/target"

echo "$tag step 2/4: cargo build --release per target"
for target in "${IOS_TARGETS[@]}"; do
  cargo rustc -v --locked --release --lib -p mobile_backup --features uniffi --target "$target" --crate-type staticlib
done

echo "$tag step 3/4: headers of the Swift bindings"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cargo build -v --locked -p mobile_backup --features uniffi-cli
"$target_dir/debug/uniffi-bindgen" generate --library "$target_dir/debug/libmobile_backup.dylib" --language swift \
  --out-dir "$work/swift" --no-format
mkdir "$work/headers"
cp "$work"/swift/*.h "$work/headers/"
# One module map that declares every crate's module: an xcframework's header folder takes one.
cat "$work"/swift/*.modulemap >"$work/headers/module.modulemap"

echo "$tag step 4/4: MobileBackupFFI.xcframework"
framework="$ios_package_dir/Frameworks/MobileBackupFFI.xcframework"
rm -rf "$framework"
libraries=()
for target in "${IOS_TARGETS[@]}"; do
  libraries+=(-library "$target_dir/$target/release/libmobile_backup.a" -headers "$work/headers")
done
xcodebuild -create-xcframework "${libraries[@]}" -output "$framework"
echo "$tag OK: $framework"
