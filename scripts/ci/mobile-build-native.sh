#!/usr/bin/env bash
# Builds the Rust library of the mobile app, one per ABI (E-27/c18, AZ-4002 AC-1): `mobile_backup` with feature
# `uniffi` (sync-core included), release profile, NDK r28 clang wrappers at API 30, and the 16 KB page-size link flag
# of src/.cargo/config.toml. Each library is copied to src/mobile/android/app/src/main/jniLibs/<abi>/
# (gitignored build output) where Gradle packages it. Then the third-party notices of the same crate graph and the
# hand-written phone entries go to src/mobile/assets/licences/notices.txt (gitignored; AZ-4621, owner decision D36).
# Nothing here builds iOS (E-28/c03). MOBILE_VAULT=1 builds the library of the v1.2 app (AZ-4025) into the same folder.
# usage: mobile-build-native.sh
set -euo pipefail

tag="[mobile-build-native]"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/mobile-common.sh"

echo "$tag step 1/4: toolchain (NDK $NDK_VERSION, API $ANDROID_API)"
bin="$(ndk_bin)"
export PATH="$bin:$PATH"
cd "$cargo_dir"
rustc --version
command -v cargo-about >/dev/null || fail "cargo-about is not on PATH (scripts/ci/mobile-setup.sh installs it)"
targets=()
for entry in "${ABI_TABLE[@]}"; do
  IFS=: read -r _ target _ <<<"$entry"
  targets+=("$target")
done
rustup target add "${targets[@]}"
target_dir="$(cargo_target_dir)"

echo "$tag step 2/4: cargo build --release per ABI ($library_package)"
for entry in "${ABI_TABLE[@]}"; do
  IFS=: read -r abi target clang <<<"$entry"
  upper="$(echo "$target" | tr 'a-z-' 'A-Z_')"
  echo "$tag $abi ($target)"
  export "CARGO_TARGET_${upper}_LINKER=$bin/${clang}${ANDROID_API}-clang"
  export "CC_${target//-/_}=$bin/${clang}${ANDROID_API}-clang"
  export "AR_${target//-/_}=$bin/llvm-ar"
  cargo build -v --locked --release --lib -p "$library_package" --features uniffi --target "$target"
done

echo "$tag step 3/4: copy to jniLibs"
for entry in "${ABI_TABLE[@]}"; do
  IFS=: read -r abi target _ <<<"$entry"
  built="$target_dir/$target/release/lib$library_package.so"
  [ -f "$built" ] || fail "cargo did not produce $built"
  install -D -m 0755 "$built" "$jni_libs_dir/$abi/$library_file"
  ls -l "$jni_libs_dir/$abi/$library_file"
done

echo "$tag step 4/4: third-party notices"
about_targets=()
for target in "${targets[@]}"; do about_targets+=(--target "$target"); done
bash "$repo_root/scripts/licences/notices.sh" mobile "$notices_file" -- \
  -m "$cargo_dir/$library_package/Cargo.toml" --features uniffi "${about_targets[@]}"
echo "$tag OK: ${#ABI_TABLE[@]} libraries in $jni_libs_dir, notices in $notices_file"
