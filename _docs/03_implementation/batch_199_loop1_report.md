# Batch Report

**Batch**: 199
**Tasks**: AZ-3988_oem_background_s9_spike
**Date**: 2026-12-12
**Tracker**: AZ-3988 In Testing with this commit
**Last cumulative review**: batches 195-197

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-3988_oem_background_s9_spike | Done (protocol, emulator baseline, help steps, interval decision); phone legs NOT-RUN(HW-DEVICE), need N13 | `components/17_android_app/tests.md` IT-17-14 | none (spike) | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 protocol written | Pass | IT-17-14 "Protocol (gate S9)": preparation per vendor, capture = MediaStore `date_added`, arrival = server `created_at`, NTP and a measured phone-server offset, 30 photos 2 minutes apart, the AC-9 pass rule |
| AC-2 delays per vendor | Emulator baseline only | 12 emulator runs of `test_automatic.py` (API 30, 33, 34, app closed): median 1.0 s, p95 and max 1.6 s. Pixel, Samsung, Xiaomi NOT-RUN(HW-DEVICE) with the exemption on and off |
| AC-3 help steps, interval | Pass | Xiaomi, Samsung, Huawei steps, all marked unverified until a device is used; `android.catchup_interval` stays 15 min, the shortest period WorkManager allows |
| AC-4 missing hardware | Pass | Every phone leg NOT-RUN(HW-DEVICE), none PASS; N13 asks for the phones |

No probe app was built: on the emulator the release app's own trigger path was already measured, and a probe only
earns its cost on the OEM phones. Docs only; no review needed.
