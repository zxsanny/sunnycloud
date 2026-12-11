---
title: Android 11 sets a large video's modification time after MediaStore has listed it, under the same change token
applies_when: a large video stays `failed` or "source changed" on the phone, or code compares a file's identity before and after a read
source: 2026-12-11, batch 189 (AZ-3994), API 30 emulator
---

- **What happens.** `fstat` of a MediaStore descriptor of a 200 MB video gives another `st_mtime` (about 0.1 s apart) some seconds
  after the row was listed with `is_pending = 0`. Size, inode and `GENERATION_MODIFIED` stay the same. Videos of 3, 9 and 40 MB
  were hashed without meeting it; it happened with nearly every 200 MB one. API 33 and 34 did not show it.
- **What follows.** "Changed while it was read" is not a final state of a photo: no new change token needs to come. The core hashes
  once more at once, and then leaves the asset pending (`backup_core.md`, wire errors).
- **Other differences of API 30 in phone tests.** `dumpsys connectivity` writes `ni{[type: WIFI[], state: CONNECTED…` instead of
  `ni{WIFI CONNECTED…` (search for `Transports: WIFI`), and `dumpsys jobscheduler <package>` lists the jobs of every app.
