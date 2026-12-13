#!/usr/bin/env bash
# Builds the iOS app for the simulator, signed to run locally (E-28, AZ-4628): the Flutter app with the Swift package
# MobileBackup. Run ios-build-native.sh first. Needs macOS with Xcode; elsewhere it prints NOT-RUN(H-IOS) and nothing
# that reads as a pass.
# usage: ios-build-app.sh
set -euo pipefail

tag="[ios-build-app]"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/mobile-common.sh"
if [ "$(uname -s)" != Darwin ]; then
  echo "$tag NOT-RUN(H-IOS): the iOS app needs macOS with Xcode"
  exit 0
fi
[ -d "$ios_package_dir/Frameworks/MobileBackupFFI.xcframework" ] || fail "run scripts/ci/ios-build-native.sh first"
require_flutter

cd "$mobile_dir"
flutter pub get --enforce-lockfile
# Signed to run locally: without a signature the simulator app cannot use the Keychain.
flutter build ios --simulator --debug
echo "$tag OK: the app is built for the simulator"
