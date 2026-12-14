---
title: An iPhone build over `ssh zxmac` fails at signing with `errSecInternalComponent`; run it in the signed-in session
applies_when: building or installing the iOS app on a real phone from zxstation
source: 2026-12-14, loop 1, N16
---

- codesign cannot use the login keychain from an ssh session. Write the build as a script, put a two-line
  `.command` file next to it that runs it with output to a log, and `open -a Terminal file.command`: it runs in the
  owner's session. Say first that a Terminal window, and maybe a keychain prompt, will appear on the Mac.
- The team: `FLUTTER_XCODE_DEVELOPMENT_TEAM`, read from a provisioning profile that already lists the phone
  (`security cms -D -i <profile>`), never written into the project. `flutter build ios --release`: a debug build
  does not start without a debugger.
- Install and start: `xcrun devicectl device install app --device <udid> Runner.app`, then `device process launch`.
  The app's log: `device copy from --domain-type appDataContainer --domain-identifier com.zxsanny.drive --source
  "Library/Application Support"` (`logs/backup.log`, no names or tokens).
- A page in the phone's Safari: `device process launch --payload-url URL com.apple.mobilesafari`. Starting another
  app suspends it. The Mac's address for the phone is on the wired adapter, not `en0`.
