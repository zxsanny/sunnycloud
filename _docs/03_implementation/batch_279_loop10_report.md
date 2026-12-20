# Batch Report

**Batch**: 279
**Tasks**: AZ-4722_google_drive_connection (11 routes, 12 wiring, `feature_off`, deploy secrets)
**Date**: 2026-12-20

## Task Results

| Task | Status | Files Modified | Tests | Issues |
|------|--------|---------------|-------|--------|
| AZ-4722_google_drive_connection | Done (with batches 276-278) | 41 files | 8 new HTTP tests pass; 11's `it` suite 473/473 | 1 Low |

## Code Review Verdict: PASS_WITH_WARNINGS

[reviews/batch_279_loop10_review.md](reviews/batch_279_loop10_review.md): one Low finding, accepted there.

## Test Suite

- `cargo test -p sunnycloud-http-api --test it`: 473 passed (the CSRF and IDOR matrices include the four routes).
  `auth_before_body` fails on macOS only (`/proc/self/status`), unrelated.
- `cargo test -p sunnycloud-server` (`api_services`, `composition_root`, `command_config`, `doctor_command`,
  `doctor_findings`, `doctor_preflight`, `serve_start`, `lazy_context`, `identity_commands`): every test passes except
  the three `with_no_ca_loadable_*` (macOS ignores `SSL_CERT_FILE`) and the pre-flight test (this Mac has 7.6 GiB free,
  under the blob volume's 10 GiB floor); none involves this change.
- `cargo test -p sc_error`, `-p sync-core`: pass.

CI-parity: PARTIAL (macOS). Run: `cargo fmt --all --check` PASS; clippy of the five changed crates with `--all-targets
-D warnings` (and the macOS-only allow) PASS; workspace `cargo check --tests` fails only in the Linux-only crates;
`check-no-sql-now`, `check-db-gates`, `check-audit-sql`, `check-licence`, `check-pinning` PASS; web client drift: the
snapshot equals `openapi_diff print` (`openapi-drift.mjs` PASS) and the client was regenerated with the locked
generator versions, which first reproduced the committed client byte for byte (gotcha `workspace-clippy-on-macos.md`).
Not run: the Linux legs (workspace clippy, coverage, `audit.sh`, the web job's own `gen:api` diff). `dev` is not pushed
until they are green on Linux.

## Discovered during implementation

| # | Scenario or question | Spec ref | Proposed handling | clear / unclear |
|---|----------------------|----------|-------------------|-----------------|
| 1 | The session expires between "Connect" and Google's return | AZ-4722 outcome | The callback reaches no port and redirects to `/imports/google-drive?error=unauthenticated`; the page asks to sign in and connect again | clear (same check as the identity link) |
| 2 | Declined consent, an unticked Drive permission, an untrusted state, Google unreachable | AZ-4722 outcome | Redirect with `access_denied` (the first two), `invalid_request`, `service_unavailable`; another host stays 400 | clear |
| 3 | The callback on a server whose files were removed after "Connect" | AZ-4722 config | 404 `feature_off` problem (review F1) | clear |
| 4 | A release install without the two files cannot start the stack (Compose refuses a missing secret file) | AZ-4722 config | Rig holds both (N21); `rig-deploy.sh init` creates them empty elsewhere; runbook note added | clear |
| 5 | `feature_off` is a new code every client meets | none | The sync client reports it with its own code; the web client regenerated | clear |

## Commit

`[AZ-4722] HTTP API: Google Drive connection routes and feature_off`. Body: one line + `Loop: 10`.

## Next: AZ-4722 to In Testing; then AZ-4723 (the import job).
