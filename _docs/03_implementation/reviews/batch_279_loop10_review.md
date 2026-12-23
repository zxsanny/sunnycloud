# Code Review Report
**Batch**: 279 (AZ-4722, 11 and 12 part) | **Date**: 2026-12-20 | **Verdict**: PASS_WITH_WARNINGS

Scope: `src/components/11_http_api/src/registry/signin/{google_drive.rs (new), handlers.rs, mod.rs}`, `registry/validate.rs`,
`services.rs`, `port_error/identity.rs`; `src/shared/error/src/code.rs`; `src/sync-core/src/wire_table.rs`;
`src/server/src/root/{api.rs, domain.rs, lists.rs}`; `deploy/compose.yml`, `deploy/rig/{compose.rig.yml, rig-secrets.sh}`;
`src/web/openapi/openapi.json` and the generated client; tests in `11_http_api/tests/it/` (new `identity/google_drive.rs`,
`harness/recording_drive.rs`) and `shared/error/tests/code_table.rs`; contracts `api_v1_surface.md` 1.24.0,
`sc_error.md` 1.4.0, `problem_details.md`; `containerization.md`, `rig_runbook.md`, `google_drive_import_setup.md`.

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| F1 | Low | Spec-Gap | src/components/11_http_api/src/registry/signin/google_drive.rs (`redirect_reason`) | A callback on a server with the import off answers a JSON 404, not a redirect |

### Finding Details
**F1: A callback on a server with the import off answers a JSON 404, not a redirect** (Low / Spec-Gap)
- Description: the four routes answer 404 `feature_off` as the task says; for the callback that is a problem body in the
  browser. Only a browser that began a connection while the files were set reaches it (the files removed in between),
  and the import page already shows "off" from `GET /connection`.
- Suggestion: none now; a redirect `?error=feature_off` is one match arm if AZ-4726's page wants it.

## Phases
1. Context: AZ-4722 outcome (the four routes under `/api/v1/imports/google-drive`, 404 `feature_off` without the
   client files, the secret files as compose secrets of the api service, optional on rig).
2. Spec compliance: begin answers Google's URL and sets the binding cookie, session only
   (`connecting_is_for_a_session_and_answers_googles_url_with_the_binding_cookie`); the state names the Google address
   and never a token (`the_state_names_the_google_address_and_never_a_token`); disconnect 204; `feature_off` on all
   four; the callback completes as the session cookie's account and lands on `/imports/google-drive`, with the reason
   when refused, and reaches no port without a live session. The Drive ACs themselves are 01's (batch 278).
3. Quality: the routes reuse sign-in's callback code (cookie names, redirects, the session-cookie check, renamed
   `session_caller`) instead of a copy; every file under 500 lines; nothing logged in the handlers.
4. Security: begin, state and disconnect are `SessionOnly` (a device token gets 403); the CSRF matrix now checks the
   POST and the DELETE (the generated plan has case data for them); the callback is a named state-changing GET, like
   sign-in's, exempt in the registry and in the matrix by the same names; its state is bound to the session and the
   browser in 01, so a callback carried to another person's browser is refused; the redirect reasons are fixed words.
   The secret files are mounted into the api service only.
5. Performance: no new work per request beyond the port call.
6. Cross-task: `feature_off` is a new `sc_error` code: the sync client reports it with its own code (`wire_table.rs`), the
   web client's code list and schema are regenerated, AZ-4726 shows "off" from it.
7. Architecture: 11 calls 01 only through `DriveConnectionService`; 12 builds `IdentityDriveConnections` in its own
   builder (only `serve` builds it), handing it 04's keyring as `SecretSealer`; the doctor list gains 01's check.
