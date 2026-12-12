#!/usr/bin/env bash
# Links the Swift package for both destinations and runs its tests (E-28/c03, AZ-3975 AC-1, AC-2): first a
# build-for-testing for a generic iPhone (arm64, unsigned), which links the device library into a test bundle, then
# the package tests on a simulator the script creates and deletes. Run ios-build-native.sh first. Needs macOS with Xcode;
# elsewhere it prints NOT-RUN(H-IOS) and nothing that reads as a pass.
# usage: ios-test.sh
set -euo pipefail

tag="[ios-test]"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/mobile-common.sh"
if [ "$(uname -s)" != Darwin ]; then
  echo "$tag NOT-RUN(H-IOS): the Swift package tests need macOS with Xcode"
  exit 0
fi
[ -d "$ios_package_dir/Frameworks/MobileBackupFFI.xcframework" ] || fail "run scripts/ci/ios-build-native.sh first"
cd "$ios_package_dir"
derived="$(mktemp -d)"
device=""
cleanup() {
  if [ -n "$device" ]; then
    xcrun simctl shutdown "$device" || echo "$tag the simulator was already off"
    xcrun simctl delete "$device"
  fi
  rm -rf "$derived"
}
trap cleanup EXIT

echo "$tag step 1/2: link for a generic iPhone"
xcodebuild build-for-testing -scheme MobileBackup-Package -destination 'generic/platform=iOS' \
  -derivedDataPath "$derived" CODE_SIGNING_ALLOWED=NO

echo "$tag step 2/2: package tests on a simulator"
device="$(xcrun simctl create sunnycloud-ios-test 'iPhone 17')"
xcodebuild test -scheme MobileBackup-Package -destination "platform=iOS Simulator,id=$device" -derivedDataPath "$derived"
echo "$tag OK: linked for iPhone and the simulator, package tests passed"
