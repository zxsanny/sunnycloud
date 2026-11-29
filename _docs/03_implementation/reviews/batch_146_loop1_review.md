# Code Review Report

**Batch**: 146, AZ-4021 (release Caddyfile, edge suite), AZ-4405 (worker log fields) | **Date**: 2026-11-29 | **Verdict**: PASS_WITH_WARNINGS after one fix round (the edge pass was FAIL on one High Security finding; fixed)

Two read-only agent passes (edge; worker and observability), each finding checked against the files; the edge reviewer
probed the pinned Caddy image with throwaway `--network none` containers.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | High | Security | `deploy/compose/Caddyfile:45,53` vs `11_http_api/src/registry/mount.rs:110` | Caddy's `path` matcher ignores case, decodes and merges slashes; the API matches the raw path case-sensitively, so `/API/x`, `/%61pi/x`, `//api/x` would get the SPA index without CSP once a bundle is served | Fixed: expression matchers on `{http.request.uri}` with the API's rule; 6 odd paths in the suite, 22 sample URIs in the check. Escalation category; applied because the fix only tightens, is reversible and copies the API's own rule; the alternative (the API emits the CSP) stays the owner's open flagged row 1 |
| 2 | Medium | Security | `Caddyfile:61`, `edgekit.py:25` | No `object-src 'none'` | Fixed: 16 §5 first, then every copy except the live `Caddyfile.mvp` (backlog) |
| 3 | Medium | Bug | `test_edge_realtime.py:38-39` | Endless loop on EOF | Fixed |
| 4 | Medium | Bug | `test_edge_listeners.py:108-142` | Ops paths expected the API's 404, which breaks once the SPA fallback answers | Fixed: "answered like an unknown page, never by the ops listener" |
| 5 | Low | Spec-Gap | `Caddyfile:59-62`, `containerization.md:135` | Caddy's own errors (empty 502) carry no CSP | Fixed in wording: "answers the API writes" |
| 6 | Low | Maintainability | `tests/compose.test.yml:353` | Healthcheck green before TLS works | Fixed: a TLS handshake probe for `PUBLIC_HOST` |
| 7 | Low | Reliability | `Caddyfile:44-50` | No response timeout on the realtime route | Fixed: 60 s (the wait for the 101 only) |
| 8 | Low | Spec-Gap | `Caddyfile:41` | `64GB` is 59.6 GiB | Fixed: `64GiB` |
| 9 | Low | Maintainability | `check-caddyfile.sh:10` | Image pin copied | Fixed: read from `tests/compose.test.yml` |
| 10 | Low | Maintainability | `stackkit.py:242-253` | `request_message` duplicated `request` | Fixed |
| 11 | Low | Performance | `test_edge_large_bodies.py:118` | 5 GiB on every core run | Backlog `core-stack-large-cases-tier` |
| 12 | Low | Maintainability | `worker/src/slot_loop/failure.rs:121-127` | `OutputInvalid`'s disposition read through a whole report | Fixed: `OutputInvalid::disposition()` |
| 13 | Low | Maintainability | `observability/src/logging/event.rs:232`, `worker/.../mod.rs:321` | A future code with a digit would be dropped unseen | Fixed: `Failure::new` checks `is_log_code` in debug builds |
| 14 | Low | Security | `event.rs:232` | The shape check is not a secrecy check | Fixed in the contract and the doc comment: the guard is the `&'static str` of the field functions |
| 15 | Low | Style | `observability/src/logging/mod.rs:70-76` | Doc comment on the wrong re-export | Fixed |
| 16 | Low | Maintainability | `worker/src/slot_loop/lease.rs:43` | The heartbeat takes the job span by side effect | Fixed: the invariant is written at the call site |

## Checked and fine

- TLS: 1.3 only for `PUBLIC_HOST`; the catch-all policy completes no handshake; h1/h2 only, no Alt-Svc; `TLS_ISSUER` other than `acme`/`internal` refuses to start.
- Port 80 answers 308 for any host and serves no API content; no dial to `:8081` or `:9090`; a forged `X-Forwarded-For` is replaced on both upstream kinds.
- No second HSTS, `nosniff` or `Referrer-Policy` at the edge; `>` replaces any upstream CSP; HEAD and OPTIONS carry it.
- `h2wire.py` handles HPACK `:status`, flow control, 1xx, trailers, RST_STREAM and GOAWAY correctly; the 5 GiB data is removed by the snapshot restore.
- Worker: every line from claim answer to job end is in the span, also after cancellation (tracing 0.1.44 enters the span on drop); lines outside a job carry no job fields; the `FailureReport` wire format is unchanged; the decoder's lines are unchanged; the new test fails without the span or the heartbeat's span.
