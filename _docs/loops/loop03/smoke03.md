# Loop 3 smoke — Files page works like a file manager

LOCAL_URL: http://localhost:18800 (isolated acceptance stack, `_docs/04_deploy/acceptance.md`; sign in with the mock IdP)
Branch: loop/3-drive-like-files

## Checks

- [x] 1. The list has no checkboxes; a click selects one file, Ctrl+click adds a second, the bar counts them (AC-1)
- [x] 2. Shift+click selects the range from the last clicked file (AC-1)
- [x] 3. A double click opens a folder, and opens a photo in the viewer (AC-2)
- [x] 4. Down moves the selection, Shift+Down extends it, Enter opens the file under the cursor (AC-3)
- [x] 5. In the photo grid Down moves by one line of tiles (AC-3)
- [x] 6. In the viewer Right and the arrow buttons step through the files; Previous is off on the first; after closing, the last shown file is selected (AC-4)
- [x] 7. The arrow keys still step after an end button lost its focus (AC-4, review fix)
- [x] 8. The row menu opens without changing the selection; Delete from it still asks (AC-5)
- [x] 9. Touch: a press and hold selects and stays selected, a tap opens (AC-5)

## Agent walk

Headless Chromium (Playwright of `tests/e2e`; a fresh profile with file uploads and touch emulation for check 9)
against the stack built from `6c82ff3b` plus the selection-bar slot fix of the next commit, 2026-12-18. A folder
`Walk-<n>` with a subfolder `Inner` and photos `p1.png`–`p8.png` was uploaded first.

| Check | Result | Observed |
|---|---|---|
| 1 | PASS | 0 checkboxes; selected p1.png, p3.png; the bar reads "2 items selected" |
| 2 | PASS | selected p2.png–p5.png |
| 3 | PASS | the folder opened; the viewer showed the photo's preview image |
| 4 | PASS | Down → p5.png; Shift+Down → p5.png, p6.png; Enter opened p6.png |
| 5 | PASS | 5 tiles per line (Inner, p1–p4 on the first); Down from p1 → p6.png |
| 6 | PASS | Right → p3.png; Previous twice → p1.png with Previous off; after closing p2.png was selected |
| 7 | PASS | Right after the end button → p2.png |
| 8 | PASS | the menu opened, p7.png stayed selected, Delete asked |
| 9 | PASS | the long press selected the folder and it stayed selected; a tap opened it |

Found and fixed during the walk: the first click of a double click showed the selection bar, which pushed the list
down so the second click hit the next row. The bar now sits in a slot of fixed height, with a short hint when
nothing is selected.

Console: only the 401 answers before signing in.

Outside these checks: `tests/e2e` "uploads the media set" still fails on two file inputs, the stale selector
already recorded in `_docs/_process_leftovers/2026-12-14_stale-browser-smoke-suite.md`.

## For the operator

none
