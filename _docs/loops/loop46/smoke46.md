# Smoke — loop 46

SMOKE: PASS (agent-verified)

- [x] Chromium: a protected zip opens, a wrong password is said, one file comes out with the right content, nothing stays in the browser
- [x] Chromium: "Zip…" makes a protected zip that opens again with its password
- [x] Chromium: two selected files dragged onto a folder are in it
- [x] The shipped ffmpeg 9.1 converts interlaced MTS clips with both kinds of camcorder sound

No local stack was started: this machine is the live server, and a test stack on it has no decoders
(`_docs/gotchas/developing-on-rig.md`). The browser checks use the built app with the fake server of the unit tests.

## For the operator, after the release

- [ ] Upload a real clip of your camcorder: it gets a thumbnail and plays. It takes some minutes to convert.
