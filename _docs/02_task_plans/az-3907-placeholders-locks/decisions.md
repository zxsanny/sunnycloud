# AZ-3907 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D26 | A folder is "cloud-managed" when Windows itself says so: `CfGetSyncRootInfoByPath` finds a registered Cloud Files sync root at or above it. No list of products or folder names is kept. Linux answers "no" | the spec names no providers or markers (AZ-3907 flagged concern 2). Reversible: yes, one function, `platform_fs/windows/cloud.rs`; if wrong: nothing, a placeholder in a folder that was not recognised is still skipped by its own attributes (`platform_fs/windows/classify.rs`, AZ-3907 Risk 1); standard: the API OneDrive, iCloud and others register with; no critical resource. Option not taken: match known folder names, which breaks with every rename and new product | replace the body of `is_in_sync_root` | 2026-12-10 |
| D27 | The 25 % hashing share applies always, not only while the user is active | nothing says how "user active" is detected (AZ-3907 flagged concern 1). A share that always holds also holds while the user is active, so AC-15 is met. Reversible: yes; if wrong: nothing, a first hash of a big folder takes longer on an idle computer; standard: the throttle of sync-core (`sync-core/src/hash_ops.rs`, `sync_hash_cpu_share`); no critical resource. Option not taken: watch keyboard and mouse, a new permission-sensitive mechanism on each system | raise `sync_hash_cpu_share`, or add the detection later | 2026-12-10 |
| D28 | Low priority belongs to the threads that read and hash files, not to the whole process | AC-7 says "the process". A process with low priority passes it on to the programs it starts: the browser opened for sign-in would stay slow, and Linux does not let a program raise it again. Reversible: yes, one call; if wrong: nothing; standard: nice value per thread, `SetThreadPriority`; no critical resource | call the same function on the main thread | 2026-12-10 |
