# Batch Report

**Batch**: 202
**Tasks**: AZ-3909_native_dialogs
**Date**: 2026-12-12
**Tracker**: AZ-3909 In Testing with this commit
**Last cumulative review**: batches 198-200

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3909_native_dialogs | Done | `_docs/04_deploy/desktop_linux_package.md` (new), 15 description, the spec | none new (the code and its unit test came with AZ-3895) | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 OS dialog every time | Pass (source, spike) | `app/dialog.rs` parents rfd's dialog to the window; read-only path field in `ui/folders.slint`. The same call measured in spike AZ-3884 on Windows and GNOME |
| AC-2 no custom browser | Pass (source) | The only list role in the UI is the server-folder list of the add form |
| AC-3 no backend | Pass | `model/tests/folders.rs`: the no-dialog message names the portal and zenity; `has_backend` runs before any dialog |
| AC-4 confirm | Pass (AZ-3900) | The question is drawn in the window, decision AZ-3895-1 |
| AC-5 package note | Pass | `desktop_linux_package.md`: portal with a file chooser or zenity, and `libdbus-1-3` |

Not run: IT-15-3 and FT-P-50 on Linux and Windows virtual machines (integration layer, left out by the owner's testing
direction of 2026-12-02). No code changed in this batch, so no test run was needed.
