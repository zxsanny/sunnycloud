# Loop 37 smoke: toolbar icons and folder tiles

Walked in Chromium on the built web app with the unit tests' fake server (`tests/ui/filesLayout.ui.spec.ts`); screenshots
looked at. No local stack was deployed: the change is in the web app only, and no request changed.

- [x] 375, 888 and 1100 px: New folder, Upload files and Upload folder are 40 px icons; the caption shows on hover and on keyboard focus; the page does not scroll sideways
- [x] 1280 px: the three buttons show icon and label
- [x] 375, 888 and 1280 px, grid: folders are 48 px tiles, icon left, name right, above the files; Down and Up go between folders and files
- [x] The row menus, the right-click menu, the vault, the editors and transfers work as before (the other browser specs)

Checks: lint, typecheck, 1616 unit tests, all 27 browser specs. NOT RUN: the rest of `web-ci.sh` (WASM build, licences, client
drift, audit) and the end-to-end specs against a real server; the main session's merge gate covers `web-ci.sh`.
