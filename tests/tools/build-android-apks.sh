#!/usr/bin/env bash
# Builds what profile android-emu installs: the release app, the same app for a plain HTTP server (which it must refuse),
# and the debug app with its instrumented tests. The server is a build setting; here it is the one of the test stack.
# usage: build-android-apks.sh OUT_DIR
set -euo pipefail

out="${1:?usage: build-android-apks.sh OUT_DIR}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
apks="$root/src/mobile/build/app/outputs"
server="SC_SERVER_URL=https://sunnycloud.test"
http_server="SC_SERVER_URL=http://sunnycloud.test:8080"

mkdir -p "$out"
"$root/scripts/ci/mobile-build-native.sh"
"$root/scripts/ci/mobile-build-app.sh" release "--dart-define=$http_server"
cp "$apks/flutter-apk/app-release.apk" "$out/app-release-http.apk"
"$root/scripts/ci/mobile-build-app.sh" release "--dart-define=$server"
cp "$apks/flutter-apk/app-release.apk" "$out/"
# Gradle takes the settings of the Dart code in base64.
(cd "$root/src/mobile/android" && ./gradlew --console=plain "-Pdart-defines=$(printf %s "$server" | base64 -w0)" app:assembleDebug app:assembleDebugAndroidTest </dev/null)
cp "$apks/flutter-apk/app-debug.apk" "$out/"
cp "$apks/apk/androidTest/debug/app-debug-androidTest.apk" "$out/"
ls -l "$out"/*.apk
