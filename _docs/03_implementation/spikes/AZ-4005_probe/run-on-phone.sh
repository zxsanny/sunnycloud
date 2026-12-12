#!/usr/bin/env bash
# AZ-4005: builds the probe for arm64 Android, waits for the phone, times Argon2id on it and removes the program.
# usage: run-on-phone.sh SERIAL   (ANDROID_HOME set; adb on PATH; BUILD_DIR optional)
# Writes only /data/local/tmp/argon-probe on the phone. WAIT_SECONDS (default 43200) bounds the wait for the phone.
set -euo pipefail

tag="[argon-probe]"
[ $# -eq 1 ] || { echo "usage: run-on-phone.sh SERIAL" >&2; exit 2; }
serial="$1"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
build="${BUILD_DIR:-$(mktemp -d)}"
ndk_bin="${ANDROID_HOME:?}/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin"
remote=/data/local/tmp/argon-probe
run_on() { timeout 600 adb -s "$serial" shell "$@" </dev/null | tr -d '\r'; }

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk_bin/aarch64-linux-android30-clang"
# From src/, so that rustup picks the pinned toolchain.
(cd "$here/../../../../src" && cargo build --release --locked --manifest-path "$here/Cargo.toml" \
  --target aarch64-linux-android --target-dir "$build")

echo "$tag waiting for $serial"
timeout "${WAIT_SECONDS:-43200}" adb -s "$serial" wait-for-device </dev/null
echo "$tag $serial is there: $(date -u +%FT%TZ)"
timeout 120 adb -s "$serial" push "$build/aarch64-linux-android/release/argon-probe" "$remote" </dev/null >/dev/null
trap 'run_on rm -f "$remote" || echo "$tag WARNING: $remote is still on the phone" >&2' EXIT
run_on chmod 755 "$remote"
echo "$tag $(run_on 'dumpsys power | grep -m1 mWakefulness=; dumpsys battery | grep -E "temperature|level"' | tr -d ' ' | tr '\n' ' ')"

# The masks of the moto g24 (Helio G85): cpu0-5 are the 1.8 GHz A55, cpu6-7 the 2.0 GHz A75.
for cores in any:ff big:c0 little:3f; do
  for set in "64 3" "64 4" "128 3" "128 4" "256 3" "256 4"; do
    echo "$tag cores=${cores%:*} $(run_on "taskset ${cores#*:} $remote $set 20 2>&1")"
  done
done
echo "$tag $(run_on 'dumpsys battery | grep temperature' | tr -d ' ')"
echo "$tag DONE"
