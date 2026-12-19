# Security lite — loop 4 (writes per person, AZ-4704)

Diff: `07271093..HEAD` without `_docs/` (23 files, 13 non-test source files, 258 non-test lines added). Date 2026-12-18.

| Trigger | Hit | Note |
|---|---|---|
| T1 sensitive path | no | no deploy, Docker, CI, env, migration or SQL file |
| T2 sensitive content | yes | `AuthClass::Session…` in `write_cap.rs::counts` (a code line); the rest are comments and test strings |
| T3 significant size | yes | 13 changed non-test source files (limit 8) |
| T4 dependencies | no | no manifest or lockfile changed |
| T5 carried finding | no | no file of an open finding changed |
| T6 stale audit | no | not a ship loop, 3 points |
| T8 revisit row | no | none added; none names `11_http_api/src/registry/mount.rs`, `write_cap.rs` or `account_cap.rs` |

Quick checks: no injection, markup, secret, log, outbound or edge-config change; no new endpoint; the change adds a
bound (writes under way per person) and refuses before the body is read.

Verdict: **ESCALATE** (T2, T3) → full audit scoped to the diff: `security_report_loop4_writes_per_person.md`.
