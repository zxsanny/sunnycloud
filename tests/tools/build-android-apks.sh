#!/usr/bin/env bash
# Builds what profile android-emu installs: the release app, and the debug app with its instrumented tests.
# usage: build-android-apks.sh OUT_DIR
set -euo pipefail

out="${1:?usage: build-android-apks.sh OUT_DIR}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
apks="$root/src/mobile/build/app/outputs"

mkdir -p "$out"
"$root/scripts/ci/mobile-build-native.sh"
"$root/scripts/ci/mobile-build-app.sh" release
cp "$apks/flutter-apk/app-release.apk" "$out/"
(cd "$root/src/mobile/android" && ./gradlew --console=plain app:assembleDebug app:assembleDebugAndroidTest </dev/null)
cp "$apks/flutter-apk/app-debug.apk" "$out/"
cp "$apks/apk/androidTest/debug/app-debug-androidTest.apk" "$out/"
ls -l "$out"/*.apk
