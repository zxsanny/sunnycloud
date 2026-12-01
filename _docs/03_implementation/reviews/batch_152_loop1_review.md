# Code Review Report

**Batch**: 152 (AZ-4416, AZ-4417, AZ-4418) | **Date**: 2026-11-30 | **Verdict**: FAIL (1 High, 2 Medium, 4 Low); one fix round, then PASS_WITH_WARNINGS

Full mode, all seven phases, one read-only pass by an independent agent; findings checked by the parent.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| F1 | High | Spec-Gap | `src/server/src/root/lists.rs:179` | Full `doctor` with no CA still printed no other findings (AZ-4417 AC) | Fixed: `IdentityAccounts` is its own service; `DoctorChecks`, tree, transfer and admin take it without building `IdentitySignIn`; test `doctor_findings::with_no_ca_loadable_full_doctor_runs_every_check_and_the_providers_check_fails_naming_the_ca`; `serve` still refuses without a CA (`serve_start::with_no_ca_loadable_serve_refuses_naming_the_ca`) |
| F2 | Medium | Performance | `src/web/src/lib/files/folder.svelte.ts:182-187` | `removedAt` grew with every node changed anywhere in the account | Fixed: held rows always, others only while a page or PATCH is in flight, dropped when it settles; cap 5,000 |
| F3 | Medium | Maintainability | 01 `config.rs:64` vs `shared/config/src/section.rs:94` | The partly-configured-provider rule exists twice | Backlog `config-refuse-plain-secret-variable` (one owner for the rule) |
| F4 | Low | Scope | `src/server/src/command_config.rs:77-94` | A half-configured provider also refused `admin setup-token`/`invite` | Fixed: `ScopedSettings` drops those problems; test `a_half_configured_provider_refuses_serve_but_not_the_invite_commands` |
| F5 | Low | Bug | `folder.svelte.ts:213` | An in-flight PATCH answer could re-list a node this client deleted | Fixed: `deletedHere`; the delete answer carries no feed position (204) |
| F6 | Low | Bug | `folder.svelte.ts:113` | A reload cleared the removal memory, reopening the race | Fixed: cleared on open only; reloaded rows filtered |
| F7 | Low | Maintainability | 01 `doctor.rs:54,123` | Every outbound build error got the CA remedy | Fixed: CA remedy for `NoTrust` only, the cause chain in the message |

## Checked and fine

- The half-configured refusal blocks no valid install (MVP OIDC complete, test stack OIDC complete, `github-oidc` both keys, Apple keys unset by default).
- `update_url` refuses nothing in use today; the 426 carries the URL; contracts `server_info.md` 1.2.0 and `http_server.md` 1.6.1 match.
- `removedAt` with the paging token, `loadMore`, a node brought back, this client's rename/move, a node never seen, a node re-created with a new id.
- No unwrap/expect in production Rust; typed errors; no polling; files within 500 lines.
