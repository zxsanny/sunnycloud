---
title: After a kill Android starts a job again later each time, and on an idle phone later still
applies_when: a phone test kills the app and waits for its job, or a job is listed as ready and does not start
source: 2026-12-11, batch 190 (AZ-3995), API 34
---

- **What happens.** After `kill -9` of the app its job comes back within a second, or after minutes, or not for 15 minutes while
  `dumpsys jobscheduler <package>` says `Ready: true`.
- **Growing waits.** Every third kill counts as a failure of the job: 30 s, then about 1 and 2 minutes within ten kills. The dump
  shows `Unsatisfied constraints: TIMING_DELAY` and `Num system stops`.
- **Idle phone.** A job that is ready at once is started when the scheduler looks, and it looks at the next event of the phone. An
  emulator left alone has hardly any.
- **In a test.** Use the phone while waiting (`Phone.use_another_app`) and allow minutes (`RESTART_SECONDS` in
  `tests/consumer/android/test_first_sync.py`).
