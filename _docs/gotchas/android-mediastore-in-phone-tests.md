---
title: Never write into MediaStore's database from the shell; grant "selected photos" with grant_media_read_for_package
applies_when: preparing photos, albums, trash or selected-photo access in tests of tests/consumer/android
source: 2026-12-10, batch 188 (AZ-3993), API 34
---

- **Database.** `sqlite3 …/external.db` as root deletes the write-ahead log the running provider has open. The provider
  goes on with the deleted file, so later changes are never seen and some photos fail to open. It looks like a bug of the app.
- **Selected photos.** The picker's own call works from the shell, one photo per call:
  `content call --uri content://media --method grant_media_read_for_package --extra 'uri:s:content\://media/picker/0/com.android.providers.media.photopicker/media/<id>' --extra android.intent.extra.PACKAGE_NAME:s:<package>`.
  The colon in the value needs the backslash, and only a picker address is accepted.
- **Order.** A change of the app's photo permissions removes its grants: set the permissions first.
- **Scan.** `--method scan_file` needs `/storage/emulated/0/…`; with `/sdcard/…` it finds nothing and says nothing.
- **Trash and pending.** `content update --uri <photo> --bind is_trashed:i:1` (or `is_pending`) does what an app's own call does.
