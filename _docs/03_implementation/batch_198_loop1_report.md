# Batch Report

**Batch**: 198
**Tasks**: AZ-3987_mediastore_asset_id_spike
**Date**: 2026-12-12
**Tracker**: AZ-3987 In Testing with this commit
**Last cumulative review**: batches 195-197

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3987_mediastore_asset_id_spike | Done (emulator legs); phone legs NOT-RUN(HW-DEVICE), need N13 | `components/17_android_app/description.md` §7, `OPERATOR_TODO.md` | none (spike, throwaway probe) | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 measurements per device and method | Pass for the emulators | §7 table: API 34 and 33, both the content-resolver write and the file overwrite with a media scan, keep the asset ID, move `generation_modified` and change the hash; API 30 file overwrite the same; API 30 resolver write refused to the adb shell (recorded); the stock gallery on emulators NOT-RUN(UI) |
| AC-2 unstable IDs reported | Pass | No measured device changed the ID; §7 states that a phone that does uploads edits as unlinked new files, with no workaround |
| AC-3 missing hardware visible | Pass | Pixel, Samsung, Xiaomi NOT-RUN(HW-DEVICE); need N13 asks for them. A moto g24 is connected but is not used until the owner says it may be written to |

Finding beyond the spec: overwriting the file and rescanning also moves `generation_added`. The app reads only
`generation_modified` as its change token, so nothing changes in the code.

The probe ran on scratch emulators on the host under the runtime lock (released). No code changed; no review needed.
