# Traceability Matrix

Generated from the coverage indexes of the five scenario files; `UNCOVERED` rows are assigned in "Uncovered Items Analysis". A row is `BLOCKED — missing data` when every test that traces to it is blocked.

## Acceptance Criteria Coverage

| AC ID | Release | Acceptance Criterion | Test IDs | Coverage |
|-------|---------|---------------------|----------|----------|
| AC-1 | v1.0 | One installation supports at least 500 registered users and 100 concurrent syncing sessions, tested at an agg… | NFT-PERF-01, NFT-RES-20, NFT-RES-21 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-2 | v1.0 | A single large-file transfer reaches at least 90% of available link speed, up to 1 Gbps (SSD or NVMe on both… | NFT-PERF-02, NFT-PERF-03, NFT-PERF-04, NFT-PERF-11, NFT-RES-02, NFT-SEC-15, NFT-SEC-18, NFT-SEC-23, NFT-SEC-24 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-3 | v1.0 | An interrupted upload resumes and re-sends at most 16 MiB (4 lanes x 2 MiB in flight plus one 8 MiB checkpoint interval). | FT-P-01, NFT-PERF-05, NFT-PERF-27, NFT-RES-01, NFT-RES-03, NFT-RES-04, NFT-RES-06, NFT-RES-26, NFT-RES-29 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-4 | v1.0 | Files up to 500 GiB can be uploaded and downloaded; finishing an upload takes constant time regardless of file… | FT-P-01, FT-P-03, FT-P-67, NFT-PERF-06, NFT-RES-01, NFT-RES-04, NFT-RES-05, NFT-SEC-20 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-5 | v1.0 | From the moment a file is closed on device A until device B holds the complete verified file, at most 5 s at… | FT-P-07, FT-P-08, NFT-PERF-08, NFT-PERF-09, NFT-RES-20, NFT-RES-21, NFT-SEC-26 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-6 | v1.0 | Server time to answer a listing of a folder with 10,000 entries is at most 300 ms at p95. The API pages large… | FT-P-09, NFT-PERF-10, NFT-RES-21 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-7 | v1.0 | Every transferred file is hash-verified end to end, with 0 undetected corruptions in transit. Corruption at r… | FT-N-01, FT-N-02, FT-P-01, FT-P-02, FT-P-03, FT-P-68, NFT-PERF-03, NFT-PERF-05, NFT-PERF-28, NFT-RES-01, NFT-RES-02, NFT-RES-03, NFT-SEC-14, NFT-SEC-20, NFT-SEC-21, NFT-SEC-22, NFT-SEC-25 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-8 | v1.0 | The later commit by server order (not client clock) becomes the current version, and the stored file is never… | FT-P-08, FT-P-10, FT-P-11, FT-P-12, NFT-RES-07, NFT-RES-08, NFT-RES-18, NFT-RES-20, NFT-RES-25, FT-P-77, FT-N-47 | Covered |
| AC-9 | v1.0 Android, v1.1 iOS | On Android, with battery optimization exempted and on Wi-Fi, a new photo uploads within 60 s of capture on a… | FT-P-29, FT-P-30, FT-P-31, NFT-PERF-12, NFT-RES-27, NFT-RES-33, FT-N-50 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-10 | v1.0 | For non-bulk uploads, a thumbnail for a 12 MP photo is ready within 5 s of upload completing, at p95, using a… | FT-N-07, FT-P-20, FT-P-21, FT-P-22, NFT-PERF-13, NFT-PERF-14, NFT-RES-19, NFT-RES-23, NFT-SEC-28, FT-N-49 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-11 | v1.0 | Transcode workers run on the operator's own machines. On a CPU-only reference worker with 4 physical cores: a… | FT-P-23, FT-P-24, FT-P-25, NFT-PERF-15, NFT-PERF-16, NFT-PERF-17, NFT-PERF-19, NFT-RES-19, NFT-RES-23 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-12 | v1.0 | A share link opens in at most 2 s, expires after 7 days by default (configurable), and revocation takes effec… | FT-N-09, FT-N-10, FT-N-44, FT-P-36, FT-P-37, FT-P-38, NFT-RES-25, NFT-SEC-06, NFT-SEC-11, NFT-SEC-16, NFT-SEC-17, NFT-SEC-18, NFT-SEC-19, FT-P-80, NFT-SEC-51 | Covered |
| AC-13 | v1.2 | The server stores only ciphertext for vault files. A vault file downloaded from the server differs byte for b… | FT-N-13, FT-P-44, NFT-SEC-39, NFT-SEC-41, NFT-SEC-42, NFT-SEC-43 | Covered |
| AC-14 | v1.2 | Vault files up to 100 MiB (configurable) are supported; larger ones are rejected with a clear message. Camera… | FT-N-14, FT-N-37, FT-P-44, FT-P-45, NFT-PERF-29, NFT-RES-LIM-08, NFT-SEC-43 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-15 | v1.0 | With 100,000 watched files, the daemon uses at most 1% CPU when idle and at most 100 MB memory; the first sca… | NFT-PERF-24, NFT-RES-LIM-06, NFT-RES-40 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-16 | v1.0 | The settings window opens within 1 s (cold start at p95 on a 2019 Windows laptop with an HDD-class disk and o… | FT-P-48, FT-P-49, NFT-PERF-25, NFT-PERF-26, FT-P-82 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-17 | v1.0 | Choosing any folder or file in the settings window opens the operating system's native dialog; no custom file… | FT-P-50 | Covered |
| AC-18 | v1.0 | A file the daemon downloaded is not re-uploaded (no echo loop), and a file still being written is uploaded on… | FT-P-51, FT-P-52 | Covered |
| AC-19 | v1.0 GitHub and generic OIDC, v1.1 Apple | Users can sign in with each configured provider. Google works through generic OIDC. The operator can enable a… | FT-N-25, FT-N-34, FT-P-62, FT-P-63, NFT-RES-24, NFT-RES-32, NFT-SEC-02, NFT-SEC-30 | Covered |
| AC-20 | v1.0 | Abuse limits apply to defined failures: bad OAuth state or code, invalid tokens, wrong device-approval attemp… | NFT-SEC-01, NFT-SEC-04, NFT-SEC-05, NFT-SEC-06, NFT-SEC-17, FT-P-79 | Covered |
| AC-21 | v1.0 | A revoked session or device stops syncing within 5 s, including live sync streams. With no internet access, e… | FT-N-30, NFT-RES-16, NFT-RES-20, NFT-RES-24, NFT-RES-26, NFT-RES-32, NFT-SEC-07, NFT-SEC-08, NFT-SEC-10, NFT-SEC-27, NFT-SEC-34, NFT-SEC-44, NFT-SEC-47, NFT-RES-41 | Covered |
| AC-22 | v1.0 | An operator following the README, with one sign-in provider ready and the default Caddy reverse proxy in the… | FT-P-69, NFT-PERF-30 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-23 | v1.0 | On an empty database, a social login without the one-time setup token creates no account; the token works onc… | FT-N-20, FT-N-21, FT-P-64, FT-P-65, NFT-SEC-01, NFT-SEC-02, NFT-SEC-38, NFT-SEC-48, FT-P-78, FT-N-46 | Covered |
| AC-24 | v1.0 | A scheduled scrub re-verifies stored blobs, reports any mismatch, and is throttled so it does not degrade use… | FT-P-43, NFT-RES-04, NFT-RES-10, NFT-RES-39, NFT-RES-LIM-05, NFT-SEC-25, NFT-SEC-26 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-25 | v1.0 | A decoder process has no database credentials, no blob-store mount and no network, and runs under CPU, memory… | FT-N-07, NFT-RES-23, NFT-RES-LIM-04, NFT-RES-LIM-09, NFT-SEC-28, NFT-SEC-29, NFT-SEC-45, NFT-SEC-46 | Covered (sandbox flags WAIVED 2026-12-02; perf budgets WAIVED 2026-12-02) |
| AC-26 | v1.0 | The daemon syncs fully with no tray icon present. On Windows it starts through a logon task. | FT-P-53 | Covered |
| AC-27 | v1.0 | Deleting an account removes its files, thumbnails, transcodes, shares and sessions from the server. The delet… | FT-P-19, NFT-RES-30, NFT-SEC-27, NFT-RES-41 | Covered |
| AC-28 | v1.1 | A worker detects an NVIDIA NVENC encoder by a test encode at start and uses it only when the operator enables… | FT-N-08, FT-P-28, NFT-PERF-18, NFT-PERF-19, NFT-RES-31, NFT-RES-LIM-09 | Covered (container NVENC part WAIVED 2026-12-02; perf budgets WAIVED 2026-12-02) |
| AC-29 | v1.0 | If the sync root is missing, unmounted or empty, or 200 or more deletions arrive in one batch, the desktop cl… | FT-N-17, FT-N-18, FT-P-59, NFT-RES-11, NFT-RES-12 | Covered |
| AC-30 | v1.0 | A blob unreferenced by a delete or overwrite is not removed before the retention period (default 7 days, conf… | FT-N-35, FT-P-16, FT-P-17, FT-P-18, NFT-RES-08, NFT-RES-09, NFT-RES-10, NFT-RES-30, NFT-SEC-27, NFT-SEC-38, NFT-SEC-47, NFT-RES-42 | Covered |
| AC-31 | v1.0 | Connecting a folder with 1,000 files of which 200 collide on path with the server (100 identical, 100 differe… | FT-P-54, NFT-RES-18 | Covered |
| AC-32 | v1.0 | On a tree with 100 evicted iCloud or OneDrive files the daemon causes 0 bytes of hydration, reports 100 skipp… | FT-P-55, NFT-RES-17 | Covered |
| AC-33 | v1.0 | An exclusively locked file is retried without CPU spin (at most 1% CPU) and uploaded within 10 s after the lo… | FT-P-56, NFT-RES-15, NFT-RES-LIM-07 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-34 | v1.0 | For save-in-place from vim, JetBrains, Word, LibreOffice and KeePassXC, the server shows exactly 1 new revisi… | FT-P-57 | Covered |
| AC-35 | v1.0 | After a 30-minute suspend with 500 files changed on a second device and locally, all devices converge within… | FT-P-58, NFT-RES-16, NFT-RES-25, FT-P-77 | Covered |
| AC-37 | v1.0 | A 40-case hostile-name corpus per OS (traversal, alternate data streams, reserved names, bidi characters, sym… | FT-N-19, FT-N-41, NFT-SEC-22, NFT-SEC-31, FT-N-51 | Covered |
| AC-38 | v1.0 | A block is acknowledged only after it is flushed to disk. After `kill -9` of the server during 100 concurrent… | FT-P-06, NFT-RES-03, NFT-RES-04, NFT-RES-06, NFT-RES-22, NFT-SEC-20 | Covered |
| AC-39 | v1.0 | 100 upload sessions that each declare 50 GiB are refused beyond the per-account session cap and the quota, an… | NFT-RES-05, NFT-RES-06, NFT-RES-LIM-01, NFT-SEC-20, FT-P-79 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-40 | v1.0 | 10,000 files of up to 1 MiB upload in at most 60 s at 20 ms round-trip time, using single-request upload for… | FT-N-38, FT-P-04, FT-P-05, NFT-PERF-07, NFT-RES-22, FT-N-48 | Covered (FT-P-05 step 3 WAIVED 2026-12-02; perf budgets WAIVED 2026-12-02) |
| AC-41 | v1.0 | After the database is restored from an older backup, every device receives `resync_required` and converges wi… | FT-P-13, FT-P-14, NFT-RES-07, NFT-RES-08, NFT-RES-13 | Covered |
| AC-42 | v1.0 | Names are unique per folder case-insensitively and are stored case-preserving; two names differing only by ca… | FT-N-04, FT-N-05, FT-N-41, FT-P-15, NFT-RES-18, NFT-SEC-22, NFT-SEC-31 | Covered |
| AC-43 | v1.0 | Blobs are encrypted on disk by the server with per-blob keys wrapped by an operator-supplied master key. A st… | FT-N-12, FT-N-33, FT-N-43, FT-P-40, FT-P-41, FT-P-42, FT-P-71, NFT-PERF-02, NFT-PERF-03, NFT-PERF-11, NFT-RES-13, NFT-SEC-23, NFT-SEC-24, NFT-SEC-25 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-44 | v1.0 | On a corpus of 100 mixed phone clips, derived storage (thumbnails plus transcodes) is at most 20% of original… | FT-P-25, FT-P-26, NFT-PERF-17, NFT-PERF-20, NFT-RES-19 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-45 | v1.0 | A stalled ffmpeg is killed within 90 s of its last progress line and retried once on CPU. Rotated and variabl… | FT-N-06, FT-P-27, NFT-PERF-21, NFT-RES-19 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-46 | v1.0 | Re-installing the Android app on a phone with 5,000 already-backed-up assets uploads 0 bytes of media; an edi… | FT-P-32, FT-P-33, NFT-PERF-22, NFT-RES-28, NFT-SEC-43 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-47 | v1.0 | Inline display is allowed only for image/jpeg, image/png, image/gif, image/webp, image/avif, video/mp4 and vi… | FT-N-11, FT-P-39, NFT-SEC-19 | Covered |
| AC-48 | v1.0 | A different OS user, and on Windows a remote client, cannot open the daemon's IPC endpoint, and the IPC schem… | NFT-SEC-32, NFT-SEC-34 | Covered |
| AC-49 | v1.0 | The updater rejects an unsigned build, a build signed with another key and a lower version; the update source… | NFT-SEC-33 | Covered |
| AC-50 | v1.0 | A 50 GiB upload from desktop Chrome, Firefox and Safari keeps worker plus page heap at most 150 MB; after clo… | FT-N-03, FT-P-67, NFT-PERF-27, NFT-RES-29 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-51 | v1.0 | A 50 GiB download completes in Chrome, Firefox and Safari with browser heap at most 200 MB. | FT-P-68, NFT-PERF-28 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-52 | v1.0 Android, v1.1 iOS | One upload-protocol implementation serves every mobile entry point (reviewed in code). A background run start… | FT-P-34, NFT-PERF-23, NFT-RES-27, NFT-RES-28, NFT-RES-LIM-03, NFT-RES-33, FT-N-50 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-53 | v1.0 Android, v1.1 iOS | With limited or partial photo access the app shows "N photos visible, tap to allow more" and backs up newly picked photos on the n… | FT-P-35 | Covered |
| AC-54 | v1.0 | Apps refuse plain-HTTP sign-in by default. | FT-N-26, NFT-SEC-11, NFT-SEC-12 | Covered (NFT-SEC-11 steps 1-2 WAIVED 2026-12-02) |
| AC-55 | v1.0 | Account creation and provider linking never use an email address from a provider that does not verify it (suc… | FT-N-22, NFT-SEC-02 | Covered |
| AC-56 | v1.0 | 12 negative OAuth callback tests pass (missing, replayed or foreign state; wrong provider, nonce, audience or… | FT-N-23, NFT-SEC-03, NFT-SEC-30 | Covered |
| AC-57 | v1.0 | The device approval page shows the requester's IP and location against the approver's, warns on mismatch, exp… | FT-N-24, FT-P-66, NFT-SEC-05, NFT-SEC-07, NFT-SEC-49, FT-P-81, FT-N-45 | Covered |
| AC-58 | v1.0 | A cross-origin POST with a valid cookie to every state-changing operation returns 403 (generated from OpenAPI… | NFT-SEC-09, NFT-SEC-10, NFT-RES-33 | Covered |
| AC-59 | v1.0 | A generated two-account matrix over every API operation and every ID parameter shows 0 successful cross-accou… | NFT-RES-LIM-02, NFT-SEC-13, NFT-SEC-14, NFT-SEC-15 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-60 | v1.2 | Moving a wrapped key and its ciphertext to another file, vault or parent folder is rejected in 1,000 of 1,000… | FT-N-15, FT-P-46, NFT-SEC-40 | Covered |
| AC-61 | v1.2 | The client rejects vault headers with memory below 64 MiB or above 512 MiB, passes below 3, parallelism other… | FT-N-16, NFT-SEC-41 | Covered |
| AC-62 | v1.2 | The web vault page serves a CSP without `unsafe-inline` or `unsafe-eval`, loads 0 third-party hosts, and afte… | FT-P-47, NFT-PERF-29, NFT-RES-LIM-08, NFT-SEC-42 | Covered (perf budgets WAIVED 2026-12-02) |
| AC-63 | v1.0 | CI fails on any RustSec advisory without a dated, reasoned ignore, and ignores older than 90 days fail the bu… | NFT-SEC-35, NFT-SEC-36, NFT-SEC-37 | Covered (`test-audit-real.sh` WAIVED 2026-12-02) |
| AC-64 | v1.0 | The API is versioned under `/api/v1`, and a client older than the minimum supported version gets a clear upgr… | FT-N-27, FT-P-70, NFT-RES-13, FT-P-79 | Covered |
| AC-65 | v1.0 | A documented backup and restore procedure (database, blobs and master key) is tested end to end in CI, and an… | FT-N-33, FT-N-39, FT-P-71, FT-P-72, NFT-RES-10, NFT-RES-13, NFT-RES-14, NFT-RES-37, NFT-SEC-46 | Covered |
| AC-66 | v1.0 | Include and exclude rules are gitignore-style patterns relative to the pair root (`*`, `**`, `?`, leading `/`… | FT-P-60 | Covered |
| AC-67 | v1.1 | When macOS denies access to a folder, the tray and settings window show "access denied: allow access in Syste… | FT-P-75 | Covered |
| AC-68 | v1.0 | After the server is killed between writing a blob and committing it, no committed revision references a… | NFT-RES-34 | Covered |
| AC-69 | v1.0 | With 50 concurrent commits on one account, a device reading the change feed from cursor 0 sees every cha… | NFT-RES-35 | Covered |
| AC-70 | v1.0 | When device A moves a folder while device B edits a file inside it, the edit ends up inside the moved fo… | FT-N-42 | Covered |
| AC-71 | v1.0 | Killing the media supervisor mid-job leaves exactly one thumbnail or transcode per (account, content has… | NFT-RES-36, FT-N-49 | Covered |
| AC-72 | v1.0 | A worker fetch of a 1 GiB blob through the internal endpoint equals the plaintext hash, and the server r… | FT-N-43 | Covered |
| AC-73 | v1.0 | After a restore, `sunnycloud doctor` lists every revision whose blob is missing; those files show as una… | NFT-RES-37 | Covered |
| AC-74 | v1.0 | After 1,000 concurrent commits and deletes on one account, the stored usage equals the sum of its curren… | NFT-RES-38 | Covered |
| AC-75 | v1.0 | Two concurrent redemptions of one invite token create exactly one account. | NFT-SEC-48 | Covered |
| AC-76 | v1.0 | A device code can be exchanged for a token exactly once; the second exchange fails, and the token cannot… | NFT-SEC-49, FT-N-45 | Covered |
| AC-77 | v1.0 | A share link follows its file across rename and move, and deleting the file makes the link answer as mis… | FT-N-44 | Covered |
| AC-78 | v1.0 Android | When the foreground app and the background worker upload the same asset at once, exactly one server file is created. | FT-P-76 | Covered |
| AC-79 | v1.0 | The internal worker endpoints reject user sessions and device tokens (403) and are not reachable through… | NFT-SEC-50 | Covered (NFT-SEC-50 step 5 WAIVED 2026-12-02) |
| AC-80 | v1.0 | The scrub never reports a blob that is being uploaded or removed by garbage collection as corrupt. | NFT-RES-39 | Covered |
| AC-81 | v1.1 iOS | When the foreground app and a background task upload the same asset at once, exactly one server file is created. | IT-18-9 | Covered (component test on DEV-IPHONE) |
| AC-82 | v1.0 | The web app plays a video in its viewer: the server's MP4, or an MP4 or WebM original; otherwise it says so and offers the download. | `preview.test.ts`, `previews.test.ts`, `smoke.spec.ts` | Covered (unit; playback in the browser smoke) |
| AC-83 | v1.0 | The web app opens a text file of at most 2 MiB of UTF-8 in an editor; a save makes a new revision, keeps CRLF and the byte-order mark, keeps another change as a conflict copy; unsaved changes are never dropped without asking. | `textFile.test.ts`, `liveFile.test.ts`, `languages.test.ts`, `TextEditor.test.ts`, `saves.test.ts`, `editor.ui.spec.ts` (real Chromium under the site CSP), `pipeline_live_edit.rs` | Covered |
| AC-95 | v1.0 | Several people edit one text at once and end with the same text | `22_live_edit/tests/text.rs`, `room/tests.rs`, `liveFile.test.ts`, `pipeline_live_edit.rs` | Covered |
| AC-96 | v1.0 | A viewer sees changes and makes none; a changed right applies within 5 s | `room/tests.rs`, `TextEditor.test.ts`, `pipeline_live_edit.rs` | Covered |
| AC-97 | v1.0 | Confirmed edits survive a hard stop; others are sent again or kept as a copy | `room/tests.rs`, `liveFile.test.ts`, `pipeline_live_edit.rs` | Covered |
| AC-98 | v1.0 | Several people edit one Excel workbook at once and end with the same one; nothing untouched is lost | `src/excel/src/tests.rs`, `room/tests.rs`, `lib/live/sheet/sheet.test.ts`, `text.test.ts`, `smoke28.mjs` | Covered |
| AC-84 | sharing | A user shares a file or folder with another user; everything outside the shared item answers 404 and nothing changes. | `shared_scope.rs` (02), `user_shares.rs`, `user_share_rules.rs` (06), `sharing/received.rs`, `sharing/received_changes.rs` (11), `matrices/idor.rs` with the share owner's ids (11), `pipeline_shared_folder.rs` (12), `ShareDialog.people.test.ts`, `SharedWithMe.test.ts` (16) | Covered |
| AC-85 | sharing | A viewer gets 403 on writes; an editor changes what lies below the shared item, not the item itself. | `shared_scope.rs`, `shared_commits.rs` (02), `sharing/received_changes.rs`, `sharing/received_uploads.rs` (11), `SharedEditing.test.ts`, `service.shared.test.ts` (16) | Covered |
| AC-86 | sharing | After a share ended or an item moved out, reads and uncommitted writes are refused; an open page stops receiving changes within 5 s. | `shared_scope.rs`, `shared_watch.rs` (02), `user_shares.rs`, `user_share_rules.rs` (06), `realtime/shared_folder.rs` (11), `client.shared.test.ts`, `SharedWithMe.test.ts` (16) | Covered |
| AC-87 | sharing | An editor's files count against the owner's quota, and each revision names its author. | `shared_commits.rs` (02), `shared_limits.rs` (03) | Covered (server ports) |
| AC-88 | sharing | Two editors uploading the same name and size get two sessions and two files. | `shared_uploads.rs` (03) | Covered (server ports) |
| AC-89 | sharing | A vault cannot be shared, is not shown in a shared folder, and an editor cannot delete or move it. | `shared_scope.rs` (02), `user_shares.rs`, `user_share_rules.rs` (06) | Covered (server ports) |
| AC-94 | vaults | A person has any number of vaults, each at its own address and shared on its own. | `service_root.rs`, `service_shared.rs` (20), `shared_vault.rs`, `vault_moves.rs` (02), `vault.several.test.ts`, `vault.ui.spec.ts` (16) | Covered |
| AC-102 | v1.0 | A person the sign-in provider no longer accepts is signed out within the check interval; an outage signs nobody out | `01_identity/tests/provider_check.rs`, `11_http_api/tests/it/identity/{signin,link,admin}.rs`, web `AdminPage`, `view`, `loginError` tests |
| AC-103 | v1.0 | Administrators read the activity log, never a file name, and delete another person by name | `07_admin/tests/{activity,deletion_request}.rs`, `01_identity/tests/{invites,device_manage}.rs`, `11_http_api/tests/it/identity/admin.rs`, `server/tests/{media,key,maintenance}_commands.rs`, web `activity`, `AdminPage.activity` tests |

## Restrictions Coverage

| Restriction ID | Restriction | Test IDs | Coverage |
|---------------|-------------|----------|----------|
| RESTRICT-01 | v1.0: server, web (Svelte 5), Android, Linux and Windows desktop, GitHub and generic-OIDC sign-in (Google thr… | FT-P-73, not in this file's area, not in this file's area (see functional, performance, security tests) | Covered |
| RESTRICT-02 | v1.1: iOS, macOS desktop, Sign in with Apple, optional NVIDIA GPU encoding. | FT-P-28, FT-P-63, FT-P-73, FT-P-75, NFT-PERF-18, NFT-PERF-19 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-03 | v1.2: end-to-end encrypted vault, released only after an external review. | FT-P-73 | Covered |
| RESTRICT-04 | Out of scope: Facebook sign-in, Intel/AMD/Apple GPU encoding (documented as experimental only). | FT-N-08, FT-N-28, FT-P-73 | Covered |
| RESTRICT-05 | Rust for the API, background workers and desktop daemons. Svelte 5 for the web client. Flutter for Android an… | FT-P-70 | Covered |
| RESTRICT-06 | Desktop (Linux, Windows, later macOS): native Rust daemon with a tray icon and a small settings window built… | FT-P-48, FT-P-50, FT-P-60, NFT-PERF-24, NFT-PERF-25, NFT-PERF-26, NFT-RES-LIM-06, NFT-SEC-31, NFT-SEC-32 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-07 | Server storage: immutable blobs named by ID on XFS (documented default) or ext4 (`blobs/<2hex>/<2hex>/<id>`),… | FT-N-04, FT-P-15, FT-P-40, NFT-PERF-01, NFT-PERF-09, NFT-PERF-10, NFT-RES-03, NFT-RES-04, NFT-RES-06, NFT-RES-34, NFT-RES-39, NFT-SEC-13, NFT-SEC-14, NFT-SEC-22, NFT-SEC-26 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-08 | Blobs are encrypted at rest by the server with per-blob keys wrapped by an operator-supplied master key (enve… | FT-N-12, FT-N-33, FT-N-43, FT-P-40, NFT-PERF-02, NFT-PERF-03, NFT-PERF-11, NFT-RES-13, NFT-RES-LIM-05, NFT-SEC-23, NFT-SEC-24, NFT-SEC-25 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-09 | A block counts as received only after a batched fdatasync. Upload sessions reserve quota at start, are capped… | FT-N-40, FT-P-06, FT-P-13, FT-P-14, NFT-PERF-01, NFT-PERF-05, NFT-PERF-06, NFT-PERF-09, NFT-RES-01, NFT-RES-03, NFT-RES-04, NFT-RES-05, NFT-RES-06, NFT-RES-07, NFT-RES-08, NFT-RES-20, NFT-RES-34, NFT-RES-35, NFT-RES-38, NFT-RES-LIM-01, NFT-SEC-20 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-10 | Replaced and deleted blobs are kept for a retention period (default 7 days, 0 to 90) through a garbage-collec… | FT-N-31, FT-P-16, FT-P-17, FT-P-19, NFT-RES-09, NFT-RES-10, NFT-RES-30, NFT-RES-37, NFT-RES-38, NFT-RES-39, NFT-SEC-27, NFT-RES-42 | Covered |
| RESTRICT-11 | Sync protocol: plain HTTPS over TCP (TLS 1.3, HTTP/2) with fixed 2 MiB blocks, at most 4 parallel lanes, BLAK… | FT-N-32, FT-P-01, FT-P-04, FT-P-05, FT-P-70, NFT-PERF-01, NFT-PERF-04, NFT-PERF-05, NFT-PERF-06, NFT-PERF-07, NFT-PERF-08, NFT-PERF-09, NFT-PERF-10, NFT-PERF-27, NFT-PERF-28, NFT-RES-01, NFT-RES-02, NFT-RES-20, NFT-RES-21, NFT-RES-22, NFT-RES-25, NFT-RES-35, NFT-RES-LIM-02, NFT-SEC-09, NFT-SEC-11, NFT-SEC-13, NFT-SEC-14, NFT-SEC-15, NFT-SEC-16, NFT-SEC-19, NFT-SEC-20, NFT-SEC-21 | Covered (NFT-SEC-11 steps 1-2, FT-P-05 step 3 WAIVED 2026-12-02; perf budgets WAIVED 2026-12-02) |
| RESTRICT-12 | Dependency floors: tokio 1.54.1 or later (1.54.0 was yanked), h2 0.4.16 or later, bytes 1.11.1 or later, rust… | NFT-RES-LIM-02, NFT-SEC-15, NFT-SEC-35, NFT-SEC-36, NFT-SEC-37 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-13 | Media: libvips thumbnails (`vipsthumbnail`) and `ffmpeg` as subprocesses. ffmpeg is built without `libfdk_aac… | 20, 21, 30, FT-P-23, FT-P-25, FT-P-69, FT-P-74, NFT-PERF-13 to 17, NFT-RES-19, NFT-RES-23, NFT-RES-LIM-04, NFT-RES-LIM-09, NFT-SEC-28, NFT-SEC-29, NFT-SEC-36, NFT-SEC-45, NFT-SEC-46, FT-N-43, NFT-RES-36, NFT-SEC-50 | Covered (sandbox flags WAIVED 2026-12-02; perf budgets WAIVED 2026-12-02) |
| RESTRICT-14 | NVIDIA NVENC is opt-in and off by default [v1.1]; CPU is the acceptance baseline. | FT-N-08, FT-P-28, FT-P-73, NFT-PERF-15, NFT-PERF-18, NFT-PERF-19, NFT-RES-31, NFT-RES-LIM-09 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-15 | Mobile backup: Android uses native WorkManager with a MediaStore trigger and user-initiated data-transfer job… | FT-P-29, FT-P-34, FT-P-76, NFT-PERF-12, NFT-PERF-22, NFT-PERF-23, NFT-RES-27, NFT-RES-LIM-03 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-16 | Docker Compose is the install; it ships Caddy as the default reverse proxy with request buffering off and rai… | FT-P-69, NFT-PERF-01, NFT-PERF-02, NFT-PERF-03, NFT-PERF-30, NFT-RES-01, NFT-SEC-11, NFT-SEC-50 | WAIVED 2026-12-02 (Caddy configuration; owner decision, `gap-decisions.md` row 38) |
| RESTRICT-17 | Built-in OAuth/OIDC client in the Rust API; identity is (provider, provider user id), never email. Providers:… | FT-N-29, FT-P-62, NFT-RES-24, NFT-SEC-02, NFT-SEC-03, NFT-SEC-04, NFT-SEC-30 | Covered |
| RESTRICT-18 | The first admin is created with a one-time setup token and the `sunnycloud admin` command. Later registration… | FT-N-20, FT-N-21, FT-N-22, FT-P-64, FT-P-65, NFT-SEC-01, NFT-SEC-02, NFT-SEC-38, NFT-SEC-48 | Covered |
| RESTRICT-19 | The server issues its own opaque sessions with refresh rotation and a reuse grace window, plus its own RFC 86… | FT-N-24, FT-P-61, FT-P-66, NFT-RES-24, NFT-RES-26, NFT-RES-32, NFT-SEC-05, NFT-SEC-07, NFT-SEC-08, NFT-SEC-09, NFT-SEC-10, NFT-SEC-34, NFT-SEC-38, NFT-SEC-44, NFT-RES-33, NFT-SEC-49 | Covered |
| RESTRICT-20 | A server with no internet access cannot authenticate users. Operators register their own provider apps. | FT-N-30, NFT-RES-24, NFT-RES-32, NFT-SEC-03, NFT-SEC-30 | Covered |
| RESTRICT-21 | The iOS app shows Google or GitHub sign-in only when the server also has Sign in with Apple enabled (App Stor… | FT-N-34, FT-P-63 | Covered |
| RESTRICT-22 | TLS for all traffic. Vault folders are end-to-end encrypted with a passphrase separate from the login and a o… | FT-N-26, FT-N-32, FT-N-37, FT-P-44, NFT-SEC-11, NFT-SEC-12, NFT-SEC-39, NFT-SEC-42 | Covered (NFT-SEC-11 steps 1-2 WAIVED 2026-12-02) |
| RESTRICT-23 | Vault crypto is one shared Rust core compiled native, to WASM and through UniFFI: chunked XChaCh… | FT-P-44, NFT-PERF-29, NFT-RES-LIM-08, NFT-SEC-39, NFT-SEC-40, NFT-SEC-41, NFT-SEC-42, NFT-SEC-43 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-24 | Last commit wins; a stale edit is kept as a conflict copy; an edit beats a delete; no version history or user… | FT-N-17, FT-N-31, FT-N-42, FT-P-10, FT-P-12, FT-P-55, FT-P-59, NFT-RES-11, NFT-RES-12, NFT-RES-15, NFT-RES-17, NFT-RES-18, NFT-RES-25, NFT-SEC-31 | Covered |
| RESTRICT-25 | Desktop daemons run at login without UI: systemd user service (Linux), Windows logon task (a service cannot o… | FT-P-53, NFT-PERF-24, NFT-RES-LIM-06 | Covered (perf budgets WAIVED 2026-12-02) |
| RESTRICT-26 | macOS: the user grants file access once in system settings when syncing protected locations. | FT-P-75 | Covered |
| RESTRICT-27 | iOS limits background work, so camera backup there is best effort. | FT-P-31 | Covered |
| RESTRICT-28 | The operator installs on their own infrastructure; hundreds of users per install; transcode workers on operat… | FT-N-31, NFT-PERF-17, NFT-RES-23, NFT-SEC-29, NFT-SEC-45 | Covered (sandbox flags WAIVED 2026-12-02; perf budgets WAIVED 2026-12-02) |
| RESTRICT-29 | Licence: AGPL-3.0 for server, workers, desktop and apps, with an App Store exception file. The worker image s… | FT-P-74, NFT-SEC-36 | Covered |
| RESTRICT-30 | Builds on GitHub Actions with actions pinned by commit SHA and image digests pinned; fallback is git.azaion.c… | NFT-SEC-33, NFT-SEC-37 | Covered (the gate is the check; tests of the gate WAIVED 2026-12-02) |
| RESTRICT-31 | Backup and restore (database, blobs, master key) and release upgrades are documented and tested. | FT-N-33, FT-N-39, FT-P-71, FT-P-72, NFT-RES-07, NFT-RES-10, NFT-RES-13, NFT-RES-14, NFT-RES-37 | Covered |
| RESTRICT-32 | Thumbnails and transcodes are encrypted at rest like every other blob. Job leases last 5 min with 3 attempts;… | FT-N-32, FT-N-38, FT-N-39, FT-N-40, FT-P-40, NFT-RES-34, NFT-RES-36 | Covered |
| RESTRICT-33 | The Android device token is excluded from backups. The vault passphrase must have at least 12 characters and… | FT-N-36, FT-N-37 | Covered |

## Coverage Summary

| Category | Total Items | Covered | BLOCKED | UNCOVERED | WAIVED |
|----------|-----------|---------|---------|-----------|--------|
| Acceptance Criteria (AC-1..80; AC-36 does not exist) | 79 | 79 | 0 | 0 | 0 |
| Restrictions | 33 | 32 | 0 | 0 | 1 |
| **Total** | 112 | 111 | 0 | 0 | 1 |

Waivers of 2026-12-02 (owner decision, AZ-4457: infrastructure tests removed; `gap-decisions.md` row 38): every AC and restriction keeps at least one test except RESTRICT-16, which is WAIVED (its row says so). Inside covered rows, the items listed in "Uncovered Items Analysis" (13 groups) are WAIVED as well: steps or parts of ACs and restrictions, and the performance budgets of 36 rows (marked "perf budgets WAIVED" in the Coverage column). A mark in a Coverage cell names the lost part; the AC or restriction itself stays covered by the other test ids of its row.

Scenarios: 265 total (blackbox 133, resilience 42, security 51, performance 30, resource-limit 9; 16 added by the architecture-sync pass of 2026-11-04); 0 marked BLOCKED. `acceptance_criteria.md` holds 79 ACs, all with at least one scenario. The 12 interaction ACs (AC-68 to AC-80 except AC-78) were covered in plan Step 5 by FT-N-42, FT-N-43, FT-N-44, NFT-RES-34 to NFT-RES-39 and NFT-SEC-48 to NFT-SEC-50; AC-78 was covered earlier by FT-P-76.

## Interaction ACs (AC-68 to AC-80): owners

Owner = owning component per `interaction-risks.md` (section "Component-owned interaction ACs"); contributors in brackets.

| AC ID | Release | Owning component (contributors) | Scenario |
|-------|---------|--------------------------------|----------|
| AC-68 | v1.0 | 02 tree (03 transfer, 04 blobstore file-before-row, 07a quota release) | NFT-RES-34 |
| AC-69 | v1.0 | 02 tree (03 transfer, 05 sync_feed; client side 13 sync_core) | NFT-RES-35 |
| AC-70 | v1.0 | 02 tree (03 transfer) | FT-N-42 |
| AC-71 | v1.0 | 08 media_jobs (09 worker_supervisor, 10 decoder) | NFT-RES-36 |
| AC-72 | v1.0 | 04 blobstore (12 operator_cli: `key-check`; 08 internal worker fetch) | FT-N-43 |
| AC-73 | v1.0 | 04 blobstore (12 operator_cli: `doctor`; 02 `TreeReader::describe_blobs`) | NFT-RES-37 |
| AC-74 | v1.0 | 07a quota (02 tree and 03 transfer: commit, delete, reserve and release) | NFT-RES-38 |
| AC-75 | v1.0 | 01 identity | NFT-SEC-48 |
| AC-76 | v1.0 | 01 identity | NFT-SEC-49 |
| AC-77 | v1.0 | 02 tree (06 sharing) | FT-N-44 |
| AC-78 | v1.0 Android | 17 android_app `mobile_backup` (13 sync_core) | FT-P-76 |
| AC-79 | v1.0 | 08 media_jobs, worker authentication (11 http_api, listener separation and absent public routes) | NFT-SEC-50 |
| AC-80 | v1.0 | 04 blobstore (12 operator_cli: `scrub run`) | NFT-RES-39 |
| AC-81 | v1.1 iOS | 18 ios_app (`mobile_backup` shared with 17) | IT-18-9 |
| AC-82 | v1.0 | 16 web_app | web unit tests, browser smoke |
| AC-83 | v1.0 | 16 web_app | web unit tests |
| AC-84 | sharing | 02 tree, 06 sharing, 11 http_api, 16 web_app | component tests |
| AC-85 | sharing | 02 tree, 16 web app | component tests |
| AC-86 | sharing | 02 tree, 05 sync_feed, 06 sharing, 11 http_api | component tests |
| AC-87 | sharing | 02 tree | component tests |
| AC-88 | sharing | 03 transfer | component tests |
| AC-89 | sharing | 02 tree, 06 sharing | component tests |

Corrections to the earlier pending table: AC-74 is owned by 07a (not 02), and AC-79 by 08 with 11 as contributor (not 01 identity).

## Uncovered Items Analysis

| Item | Status | Reason | Risk | Mitigation |
|------|--------|--------|------|-----------|
| RESTRICT-16 (Caddy default proxy, buffering off, raised body limit); FT-P-69 step 3 | WAIVED 2026-12-02 | Caddy configuration is not product logic; infrastructure tests deleted (owner decision) | A Caddyfile edit can break buffering or the body limit unseen | Verified by use on the rig (AZ-4448); the doctor `proxy` check reports a missing body limit |
| NFT-SEC-11 steps 1-2 (TLS 1.3 only, ALPN h2, no h3, port 80 redirect) | WAIVED 2026-12-02 | TLS version and redirect are Caddy's; edge suite deleted | Caddy default change | AC-54 and RESTRICT-22 stay covered by FT-N-26, NFT-SEC-12 |
| FT-P-05 step 3 (2 MiB block and 5 GiB over HTTP/2, no 413) | WAIVED 2026-12-02 | The Caddy body limit is a Caddyfile line | A 413 from Caddy on large uploads | Block protocol stays tested (FT-P-04, FT-N-38, Rust transfer tests) |
| NFT-SEC-50 step 5 (no TCP to `api:8081`, no Caddy handler for worker routes) | WAIVED 2026-12-02 | Network exposure of port 8081 is Compose/Caddy configuration | Worker listener reachable from outside | Steps 1-4 stay (IT-11-9, Rust listener tests) |
| Forged `X-Forwarded-For` through Caddy (IT-11-9, AC-20, NFT-SEC-07) | WAIVED 2026-12-02 | Header replacement is a Caddyfile directive | Caddy appends instead of replacing | API logic stays covered by `middleware/client_ip.rs`; doctor `proxy` check warns on an empty trusted-proxy list |
| Caddy compression (AZ-4420) and realtime WebSocket route; no ids | WAIVED 2026-12-02 | Caddyfile directives | none for product logic | Realtime feature stays covered by `pipeline_realtime.rs`, `web-live.spec.ts` |
| AC-25 sandbox flags: NFT-SEC-29 steps 1-3, ST-10-1, RESTRICT-13 and RESTRICT-28 sandbox parts | WAIVED 2026-12-02 | Deployment sandbox flags (network none, no secrets, no blob mount, seccomp, cap-drop) are Docker's; no sandbox check stays | A compose edit could weaken the decoder sandbox unseen | AC-25 stays covered by IT-10-2, IT-10-17, ST-10-2/3/4, FT-N-07, NFT-SEC-28 |
| IT-10-15 (ptrace, `process_vm_*` denied), IT-10-12 (limits in a container), IT-10-14/16/19 (restart policy), IT-10-20 NVENC part | WAIVED 2026-12-02 | Kernel, cgroup, restart-policy and GPU behaviour of the container; 33 container cases deleted | Container limits or restart policy regress unseen | Host tests stay: `containment.rs`, `socket_loop.rs`, `src/limits.rs`, `video_kills.rs`, `nvenc_probe.rs` |
| RESTRICT-30, NFT-SEC-37 tests of the pinning gate | WAIVED 2026-12-02 | The gate `check-pinning.sh` is the check; only the proof that it can fail is deleted | The gate silently stops failing | Dockerfile FROM-digest check stays as a `supply-chain` step |
| AC-63, NFT-SEC-35 `test-audit-real.sh` | WAIVED 2026-12-02 | `audit.sh` with `cargo audit/deny` is the gate; date logic stays tested by `test-audit.sh` | none beyond the gate | `test-audit.sh` kept |
| NFT-SEC-36 image content (users, labels, layers, tool listing); NFT-SEC-38 secrets in layers; FT-N-35 tests of `check-release-symbols.sh` | WAIVED 2026-12-02 | Image content checks and tests of a gate; signing is release workflow | A secret in a layer or a test clock in a release binary unseen by tests | `check-release-symbols.sh` stays as a gate; gitleaks and `.dockerignore` remain |
| AZ-4444, AZ-4447, AZ-4448 task ACs and the rig loopback exposure | WAIVED 2026-12-02 | Deployment config (compose files, rig bundle), no product id | Compose edit exposes a port | Runbooks and `mvp_exposure_review.md` stay the control |
| Performance budgets: PT-01-1, PT-02-1/3/4, PT-03-1..4, PT-04-1..4, PT-05-1..4, PT-06-1..3, PT-07-1/2, PT-07a-1, PT-08-1, PT-08-2 (PT-08-3 stays in nightly `pipelines-large`), PT-09-1..3, PT-10-1..3, PT-12-1/2, PT-16-4; all of `performance-tests.md` (NFT-PERF-01..30) and `resource-limit-tests.md` (NFT-RES-LIM-01..09) | WAIVED 2026-12-02 | Budgets measured only on reference hardware (REF-SRV, REF-CPU4); `NOT-RUN(HW-REF)` since creation, never a PASS | Slowdowns pass unseen | Functional behaviour of each AC stays tested |

## Architecture-sync additions (greenfield Step 5, 2026-11-04)

Inputs: `architecture.md`, `system-flows.md` error rows, component interfaces and the owner-approved `ui_mockups/` (DESIGN.md §8). Each flow error row without a system-level scenario got one; covered rows were left alone. Coverage stays 112 of 112.

| Test ID | Source | Traces to |
|---------|--------|-----------|
| FT-P-78 | F1 "Token lost from log"; 12 `admin setup-token` | AC-23 |
| FT-P-79 | 16 §5 error handling; mockup `web-files.html` "Errors", `web-public-share.html` "Rate limited" | AC-64, AC-39, AC-20 |
| FT-P-80 | 06 `create` (`TargetNotShareable`); mockup `web-share-dialog.html` "Link created", "Folder" | AC-12 |
| FT-P-81 | mockup `web-device-approval.html` "Different location" (deny is primary, approve needs confirmation) | AC-57 |
| FT-P-82 | 15 §5 "No hidden state"; mockup `desktop-settings.html` Settings tab | AC-16 |
| FT-N-45 | F3 "User denies", "Polling too fast" | AC-57, AC-76 |
| FT-N-46 | 07 `LastAdmin` (409); mockup `web-admin.html` "Last admin" | AC-23 |
| FT-N-47 | F8 "Delete of an already deleted node" | AC-8 |
| FT-N-48 | F5 "One entry has an invalid name or stale base", "Batch too large" | AC-40 |
| FT-N-49 | F10 "Revision superseded or file deleted while queued" | AC-10, AC-71 |
| FT-N-50 | F16 "Asset deleted between listing and upload", "Quota exceeded"; mockup `android-backup.html` "Needs attention" | AC-9, AC-52 |
| FT-N-51 | F9 "Server rejects a name" | AC-37 |
| NFT-RES-40 | F9 "Watcher overflow" (Linux watch limit, rescan-only) | AC-15 |
| NFT-RES-41 | F13 "In-flight upload commits" | AC-27, AC-21 |
| NFT-RES-42 | F12 "Crash between unlink and row delete" | AC-30, RESTRICT-10 |
| NFT-SEC-51 | 06 `open` (`PasswordRequired` has no file fields); mockup `web-public-share.html` "Password" | AC-12 |

Not added: the F15 "Server stops mid-run" row (oldest-first resume needs a new read-only probe; scrub coverage stays with FT-P-43, NFT-SEC-26 and NFT-RES-39) and UI states that only restate covered behaviour (verified and unverified download labels: FT-P-68; limited photo access: FT-P-35). New owner decisions from the mockups: `spec-gaps.md` G-AS-1 and G-AS-2.

<!-- autodev-step5-post-architecture-pass: 2026-11-04 -->

## Google Drive import (loop 10, epic AZ-4721, 2026-12-20)

The epic adds no project-level AC: its acceptance checks are the task specs' (`_docs/02_tasks/done/AZ-4722` to
`AZ-4726`, `AZ-4731`, `AZ-4732`), unit tests of core logic on the real PostgreSQL (owner, 2026-12-02). No black-box
scenario is added: the five new paths under `/api/v1/imports/google-drive` (connection, callback, runs, runs/current, folders) are checked by 11's in-process HTTP tests,
the CSRF and coverage matrices, and Google itself is outside the product boundary (a fake `DriveSource`).

| Check | Epic outcome (`_docs/02_tasks/backlog/google-drive-import.md`) | Tests | Status |
|-------|-----------|-------|--------|
| AZ-4722 1-4 (consent URL and PKCE, sealed token, disconnect revokes once, `invalid_grant` → reconnect needed) | 1 connect, 4 disconnect; constraint: token sealed | `01_identity/tests/google_drive.rs`, `11_http_api/tests/it/identity/google_drive.rs`, `contracts/tests/google_drive.rs` | Covered |
| AZ-4723 1-3 (plan from a listing, space check, pause/resume/cancel without a double copy) | 2 choose and space check, 3 the copy | `03_transfer/src/import/drive/{plan_tests,listing_tests}.rs`, `03_transfer/tests/transfer/drive_import.rs` | Covered |
| AZ-4724 1-2 (a change list into steps, an expired token re-plans) | 4 keep in sync | `sync_tests.rs`, `syncing.rs` unit test, `drive_sync.rs` | Covered |
| AZ-4725 1-2 (the frame's content, to the owner only; about one a second, a state change at once) | 3 progress | `progress_tests.rs`, `drive_progress.rs`, `11_http_api/src/realtime/drive_frames/tests.rs`, `tests/it/realtime/drive_import.rs` | Covered |
| AZ-4726 1-3 (each page state, progress only from frames, disconnect asks once) | 1-4 on the page | `src/web/src/pages/import/view.test.ts`, `src/web/src/pages/GoogleDriveImportPage.test.ts` | Covered |
| AZ-4731 1-4 (subfolders sorted, a missing chosen folder skipped, a malformed id refused before Google, the picker) | 2 whole Drive or chosen folders | `import/drive/folders.rs`, `listing_tests.rs`, `plan_tests.rs`, `drive_import.rs`, `tests/it/identity/google_drive_folders.rs`, `picker.test.ts` | Covered |
| AZ-4732 1-3 (revoke at erase, a failed revoke still erases, two audit events with ids only) | 4 disconnect revokes; decisions D19, D20 | `01_identity/tests/google_drive_erase.rs`, `07_admin/tests/purger/drive_grant.rs` | Covered |

## Computers of members that keep encrypted copies (loop 14, epic AZ-4473, 2026-12-22)

Scenarios S1 to S12 of `_docs/02_task_plans/storage-machines-of-members/feature-description.md`. Unit tests of core logic on the
real PostgreSQL (owner, 2026-12-02); the real program and package run once by hand, `_docs/loops/loop14/smoke14.md`. Test paths are
under `21_data_server/tests/` unless a path says otherwise.

| Scenario | Tests | Status |
|---|---|---|
| S1 a member adds a computer | `lending` (a code joins one computer once), `lent/program.rs`, `src/server/tests/pipeline_storage_machine.rs`, `pages/LentStorage.test.ts` | Covered |
| S2 a person who signed up without an invite | `lending` (only after an administrator allows it), `pages/LentStorage.test.ts` | Covered |
| S3 another member's computer | `lending` (not found, an administrator reaches all) | Covered |
| S4 off for a week | `lent` (replaced, its copies stay on record), `lent/program.rs` | Covered |
| S5 a cut transfer | `lent/program.rs` (goes on where it stopped), `lent/prove.rs` | Covered |
| S6 a full disk or a lower limit | `lent` (gives copies back), `lent/program.rs` (nothing past the limit or into the owner's free space) | Covered |
| S7 a damaged or missing copy | `lent/prove.rs` (a wrong answer), `lent/program.rs` (noticed and fetched again) | Covered |
| S8 a damaged file on the main server | `lent/repair.rs`, `lent/program.rs` (comes back in pieces) | Covered |
| S9, AC-27 an account is deleted | `lent` (ordered erased at once, also during a stop) | Covered |
| S10 200 files gone within a day | `lent` (stop until an administrator releases it; an account is no mass deletion), `pages/LentStorage.test.ts` | Covered |
| S11 a computer removed, its owner disabled or deleted | `lent`, `lending`, `lent/program.rs` (a refusal erases nothing, a removal everything) | Covered |
| S12 an older database restored | `lent` (must join again; copies brought along are used) | Covered |

## Files that live only on lent computers (loop 18, epic AZ-4473, 2026-12-22)

Scenarios M1 to M15 of `_docs/02_task_plans/files-move-to-lent-space/feature-description.md`. The same rule: unit tests of core
logic; the real program, two lending computers of two people, `_docs/loops/loop18/smoke18.md`. `lent/` is under
`21_data_server/tests/`, `stored/` under `04_blobstore/tests/`.

| Scenario | Tests | Status |
|---|---|---|
| M1, M2 a full main disk, one person who lends | `lent/leave.rs`, `21/src/lent/mover.rs` (15 % and 20 %) | Covered |
| M3 a moved file changes hands, is previewed | `lent/leave.rs` (previews stay); a move changes neither owner nor node | Covered |
| M4 opened, skipped through | `stored/lent.rs` (whole, ranges) | Covered |
| M5, M7 one holder off, silent, slow or wrong | `stored/lent.rs`, `lent/reading.rs`, `21/src/reading/tests.rs` | Covered |
| M6 both off (AC-73) | `stored/lent.rs`, `11_http_api/tests/it/problem`, `web/src/lib/files/offline.test.ts` | Covered |
| M8 silent for a week | `lent/moved.rs` | Covered |
| M9, M10 removed, a lower limit | `lent/moved.rs`, `lent/last_copies.rs` | Covered |
| M11, M12 account or file deleted | `lent/moved.rs`, `stored/moved.rs` | Covered |
| M13 the server stops in between | `stored/moved.rs` (the mark goes, the file stays) | Covered |
| M14 an older database restored | `lent/moved.rs`, `lent/last_copies.rs` (the server only believes to have the file) | Covered |
| M15 a data server is given a moved file | `stored/lent.rs` | Covered |
| AC-39, AC-74 the shared space | `lent/leave.rs` (computers that are mostly on), `21/src/lent/pool.rs` | Covered |
