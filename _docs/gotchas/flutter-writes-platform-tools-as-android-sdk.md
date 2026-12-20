---
title: Flutter run without ANDROID_HOME on zxstation writes ~/android-platform-tools as the SDK into local.properties
applies_when: gradlew fails with "LicenceNotAcceptedException ... ndk;28.2.13676358" or "Using Android SDK: /home/zxsanny/android-platform-tools"
source: 2026-12-20, loop 11, AZ-4729 (Kotlin vault tests)
---

The SDK on zxstation is `~/Android/sdk` (lower-case `sdk`; there is no `~/Android/Sdk`). `adb` on the PATH comes from
`~/android-platform-tools`, and any `flutter pub get` / `flutter analyze` run without `ANDROID_HOME` makes Flutter take that
folder as the SDK and write it into the gitignored `src/mobile/android/local.properties`. Gradle then wants to install the
NDK there and fails on licences. Fix: run Flutter once with the environment of
`android-build-needs-jdk-21-on-zxstation.md` (`ANDROID_HOME=~/Android/sdk`), which rewrites `sdk.dir`.
