# Code Review Report

**Batch**: cumulative 195-197 (AZ-3999 albums, AZ-3672 sign-in check, AZ-3673 backup check) | **Date**: 2026-12-12 | **Verdict**: PASS

Scope: the union of `1b72538^..6619575` outside `_docs` (34 files, +907/-68), all seven phases.

| Phase | Result |
|-------|--------|
| 1 Spec | The three specs' ACs map to tests or the source check (batch reports 195-197). AZ-3672 AC-5 and AZ-3673 AC-6 name calls that differ from the code (`refresh` has no production caller; uploads are `BackupApi`, not `SyncApi`); both specs now say so |
| 2 Tests | New tests fail when their guard is removed: the `connecting` lock (session.rs), seeded breaks in the caller check (sign-in and backup chain) |
| 3 Quality | `Albums.of` and `Albums.SQL` give the same album (both case-insensitive on `DCIM/`, both keep a null folder name out of Camera). The one empty `onError` in `app.dart` has a named outcome: the failure stays in the future the albums page shows. Settings from the wire pass `buckets` explicitly, so null still means every album |
| 4 Security | No token in the new channel command or snapshot field; `listAlbums` returns names and counts only. `.dockerignore` only adds build output |
| 5 Performance | The album list is a MediaStore scan on a pool thread, asked again only when sign-in, running, access or settings change (value equality on `BackupSettings`) or the app resumes; no timer |
| 6 Consistency | One wiring script (`mobile-check-callers.sh`) for sign-in and backup instead of two; `mobile-check-one-uploader.sh` keeps the other half (no second path) |
| 7 Architecture | No new layer, cycle or cross-component import; ADR-013 (one uploader in Rust) holds |

File length: only the generated `mobile_backup.kt` bindings are over 500 lines (exempt). Dart files are formatted at 120.

No findings.
