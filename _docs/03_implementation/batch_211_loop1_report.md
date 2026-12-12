# Batch Report

**Batch**: 211
**Tasks**: AZ-4622_desktop_licences_notices
**Date**: 2026-12-12
**Tracker**: AZ-4622 In Testing with this commit
**Last cumulative review**: batches 201-203 (204-206 from the merged worktree session)

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4622_desktop_licences_notices | Done | `scripts/ci/desktop-build-settings.sh`, `scripts/licences/notices.sh` (one argument group per program), `licences/extra/slint-attribution.txt` (new), `.github/workflows/ci.yml` (cargo-about in `settings-release`), `src/desktop/settings/` (`app/licences.rs` new, About button, message and effect, `tempfile` dev dependency), `src/Cargo.lock`, `_docs/04_deploy/desktop_linux_package.md` | `cargo test -p sunnycloud-settings` passes; clippy `-D warnings`, rustfmt, shellcheck clean; settings dependency check OK | None |

| AC | Result | Evidence |
|----|--------|----------|
| AC-1 file from the build | Pass | `desktop-build-settings.sh`: 290 entries (window and daemon graphs on this Linux host), Slint crates under GPL-3.0-only, `check-notices.sh desktop` OK |
| AC-2 opened from About | Pass (unit) | `licences.rs`: the opener command gets the file beside the program; model test: the button's message becomes the effect. The window was not looked at on a screen |
| AC-3 missing file | Pass (unit) | a missing file is an error and nothing runs; the failure sets the About note, cleared by the next try |

Not run: the `settings-release` CI job (nightly and manual only) and Windows (the opener there is Notepad).
