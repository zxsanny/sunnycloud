---
title: After the user swipes the app away, WorkManager cancels the job that starts the app next
applies_when: a WorkManager job with a content trigger sometimes does nothing, or scheduling background work on Android
source: 2026-12-11, batch 189 (AZ-3994), WorkManager 2.10.2, API 34
---

- **What happens.** A swipe from the recent apps, and `am kill`, end the process with the reason `USER REQUESTED`
  (`dumpsys activity exit-info <package>`). At the next process start WorkManager takes this for a force stop and registers all
  jobs anew. The job that caused the start is cancelled before it ran (`cancelled while waiting for bind` in
  `dumpsys jobscheduler`), and a new content trigger waits for the next change. It is a race, so it does not fail every time.
- **What the app does.** `BackupSchedule.processStarted` asks for a backup at every process start while the trigger is armed.
- **Steps of `am instrument`.** The process ends right after the step, and WorkManager stores a change in the background: wait for
  a query of the same work before the step reports.
- **Metered Wi-Fi.** `cmd netpolicy set metered-network <ssid> true` works and still exits with 255.
- **Release build.** Room 2.6.1 (under WorkManager 2.10.2) does not keep the constructor of its database class, so R8 removes it and
  only the release app crashes at its start (`NoSuchMethodException: androidx.work.impl.WorkDatabase_Impl.<init>`). The rule is in
  `proguard-rules.pro`. A test of anything that a library creates by reflection needs the release build.
