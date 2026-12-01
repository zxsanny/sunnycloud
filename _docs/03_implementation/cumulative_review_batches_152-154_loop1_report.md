# Cumulative review, batches 152-154 (loop 1)

**Date**: 2026-12-01 | **Verdict**: PASS_WITH_WARNINGS (0 Critical, 0 High, 4 Medium, 8 Low)

One read-only pass by an independent agent over commits e3193d1 (152), the batch 153 commit and 00fcdd8 (154) and their
reports; findings checked by the parent.

| # | Severity | Title | Outcome |
|---|----------|-------|---------|
| C1 | Medium | Provider key lists written twice in `IdentityConfig::from_settings` | Backlog `identity-provider-keys-one-table` |
| C2 | Medium | The ceiling rule is enforced in 4 places (table, worker, 01, decoder runner) | Backlog `config-bind-ceilings-in-every-environment` extended (decoder runner, remove `FAR`/`deadline()`) |
| C3 | Medium | Folder store removal memory is 4 linked pieces of state | Backlog `folder-store-removal-memory-one-structure` |
| C4 | Medium | Deploy docs say the Compose file gives Caddy the `${PUBLIC_HOST}` alias, but the release compose file is an outline | Fixed: "outline only until `release-compose-file-public-alias`" |
| C5 | Low | 11 description omitted `version` in `ServerInfo` | Fixed |
| C6 | Low | Helper config omitted `SecretInVariable` and the ceiling exceptions | Fixed |
| C7 | Low | A non-strict-semver release `VERSION` silently keeps the web's 0.x | Backlog `web-version-refuses-non-semver-release` |
| C8 | Low | The literal `e2e` appears in the consumer test and 3 build args | Ignored (a fourth use would read it from the environment) |
| C9 | Low | The compression suite depends on the bundle layout | Ignored |
| C10 | Low | Two test files within 6 lines of the cap; one matches source text | Backlog `identity-wiring-check-by-behaviour` |
| C11 | Low | The deployed MVP Caddyfile has no `encode` | Added to backlog `mvp-caddyfile-follows-release-hardening` |
| C12 | Low | A bad `update_url` is refused only when the HTTP server starts, not by `doctor` | Ignored for now |

## Checked and fine

One source for the server version (`build_info::VERSION`) and the web version (the same `VERSION` argument); config
refusals are consistent and never print a secret value; `environment` is read once; `encode` is only in the web
`handle`; CSP unchanged; no new global state, no unwrap/expect or silent catch in production code; contracts, dependency
table and commit ids consistent; the largest touched source file is 480 lines.
