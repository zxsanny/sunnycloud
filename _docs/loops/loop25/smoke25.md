# Loop 25 smoke — the beams of the logo turned 14° clockwise and made smaller

The drawings were rendered and looked at; no local stack was deployed.

- [x] `favicon.svg` in Chromium at 200, 64, 32 and 16 px, on white and on dark: three beams, none cut off
- [x] Android launcher drawing, rendered in a circle mask: eight smaller beams
- [x] iPhone icon: all 15 files rendered again from `favicon.svg`
- [ ] NOT RUN: the iOS build (needs a Mac), the phone app on a real device

Checks: daemon fmt, clippy and tray tests; `flutter test` (73) and analyze of `lib/src/ui`; web lint, typecheck and unit
tests (1429); the five quick repository checks. NOT RUN: the workspace coverage job, the other clippy legs and the rest
of `web-ci.sh`; the main session's merge gate covers them.
