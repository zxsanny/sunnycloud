---
title: An emulator snapshot saved before Wi-Fi is up never gets a network; a local-transport backup says "rejected" when there is nothing to copy
applies_when: writing or debugging tests of tests/consumer/android, or a phone run where every test fails in `reset`
source: 2026-12-10, batch 187 (AZ-3992), API 33
---

- **Network after a reset.** `sys.boot_completed` is 1 several seconds before the phone joins its Wi-Fi. A snapshot taken in
  between stays without a network after every load, however long one waits. `run-in-container.sh` waits for a ping of the
  server before it saves `clean`.
- **Backups.** `bmgr backupnow` with the local transport answers "Transport rejected package because it wasn't able to
  process it at the time" when the app has zero bytes to copy (`checkFullBackupSize(0)`), so for an app that excludes
  everything this is the good answer. With `is_device_transfer=true` in `backup_local_transport_parameters` Android 12 and
  later ignore `allowBackup="false"`. The debug app without its extraction rules answers "Size quota exceeded": it copies.
- **Log.** Android 11 itself logs the whole address of a private scheme (`ActivityTaskManager`, `wm_create_activity`), with
  its query. Android 13 and 14 do not. `logcat --uid` does not exist on 11.
- **Searching files.** `grep -r /sdcard` finds nothing (a symbolic link); use `/data/media/0`.
- **Crash.** The emulator (37.2.13) that runs already dies now and then when it loads a snapshot (a segmentation fault in
  `libgfxstream_backend.so` or an abort, after "Failed to find ColorBuffer" or "stale colorbuffers" in `emulator.log`); every later
  test then says "could not connect to TCP port 5554". Three of five runs on API 34 on 2026-12-11. So `Phone.reset` ends the
  emulator and starts a new one from the snapshot (`-snapshot clean`, about 7 s). `-gpu swangle` dies at the first app start.
