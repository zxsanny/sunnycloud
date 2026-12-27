# Smoke — loop 47

SMOKE: PASS (agent-verified)

- [x] Chromium: a Word file with a picture opens in a vault, is edited, saved encrypted, and opens again with the edit (failed before the fix)
- [x] Chromium: an empty Word file and a workbook of a vault still open and are saved
- [x] Chromium: two people edit one Word file on the Files page; its picture is shown

No local stack was started: this machine is the live server (`_docs/gotchas/developing-on-rig.md`). The browser checks use the
built app with the fake server of the unit tests.

## For the operator, after the release

- [ ] Open the vault file from the screenshot again. The agent cannot see it: if it is still refused, it has something else the
  engine cannot save, and the browser's console (F12) names it after "The file cannot be edited here."
