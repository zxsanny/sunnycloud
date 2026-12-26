# Feature assessment — loop 43

loop: 43
feature: hygiene
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | The answer to a batch is lost and its receipt expires | covered | `small_upload_expired.rs`: files in the folder are not sent again |
| 2 | One of its files is missing or was changed meanwhile | covered | same file: that one is sent again |
| 3 | Two entries of one name and content, one file on the server | covered | same file |
| 4 | The folder is gone, or cannot be read now | covered | same file: nothing counts as committed; the batch is kept |
| 5 | First sync of many folders | covered | `first.rs`: eight listings at once, no folder twice |
| 6 | A folder goes away while folders are made | covered | `first.rs` |
| 7 | Light and dark in browsers before Chrome 123 | covered | `bundle.test.ts`: no `light-dark()` in the build; not tried in such a browser |
| 8 | The Android emulator, the acceptance stack on rig | out-of-scope | back in `hygiene.md` |
