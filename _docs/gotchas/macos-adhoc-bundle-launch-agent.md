---
title: A rebuilt unsigned (ad-hoc) app whose login agent was registered before fails to start it: `OS_REASON_CODESIGNING`
applies_when: testing SMAppService start-at-login with a development bundle on the Mac
source: 2026-12-13, loop 1, AZ-3920
---

- The system remembers the signature of the build it registered; an ad-hoc signature changes with every build.
  `launchctl print gui/$(id -u)/<label>` then shows `spawn failed`, and the job stays registered.
- Unregister it from the app. To test a new build, copy the bundle, give the copy a new `CFBundleIdentifier`
  (`plutil -replace`), and sign it again with `codesign --force --sign -`.
- Never `sfltool resetbtm`: it resets every background item of the user.
