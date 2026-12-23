# Loop 24 smoke — beams on the sun of the logo

The drawings were rendered and looked at; no local stack was deployed.

- [x] `favicon.svg` in Chromium at 200, 64, 32 and 16 px, on white and on dark: three beams (operator: "make 3 instead of 4", "remove the most left", "a bit shorter"), none cut off
- [x] Android launcher drawing, its paths rendered in a circle mask: eight beams inside the mask
- [x] Desktop tray: the pixels of `picture::logo()` as a picture
- [x] iPhone icon: all 15 files rendered from `favicon.svg` on white, sizes as in `Contents.json`, opaque
- [ ] NOT RUN: the iOS build (needs a Mac), the phone app and the launcher icon on a real device

Checks: daemon fmt, clippy and tray tests; `flutter test` (73) and analyze of the changed file; web lint, typecheck, unit
and browser tests; the five quick repository checks. NOT RUN: the workspace coverage job, the other clippy legs and
the rest of `web-ci.sh`; the main session's merge gate covers them.
