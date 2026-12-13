---
title: The iOS simulator app needs local signing for the Keychain, and builds for arm64 only
applies_when: building or launching src/mobile/ios, or changing Runner.xcodeproj or scripts/ci/ios-build-app.sh
source: 2026-12-13, AZ-4628 on zxmac
---

`flutter build ios --simulator --no-codesign` builds, but the app then cannot use the Keychain (`OSStatus -34018`) and
the sign-in screen shows "The phone could not remove the sign-in". Build without `--no-codesign` (signed to run
locally, no developer team needed): `scripts/ci/ios-build-app.sh` does.

The Rust xcframework has the Apple silicon simulator only, so the project sets
`EXCLUDED_ARCHS[sdk=iphonesimulator*] = x86_64`; without it the link fails with about 100 undefined `_uniffi_*`
symbols.
