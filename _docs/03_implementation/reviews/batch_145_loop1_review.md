# Code Review Report

**Batch**: 145, AZ-3971 (D11 lookup without `size`, membership check), AZ-4008 (D13 `generate_passphrase`), AZ-4006 (D9, docs), IT-10-20 (D10 metadata-bomb cases) | **Date**: 2026-11-29 | **Verdict**: PASS_WITH_WARNINGS after one fix round (the vault pass was FAIL on one High, a docs overclaim; fixed)

Two read-only agent passes (sync and decoder; vault and D9), each finding checked here against the code.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | High | Spec-Gap | `vault_core_api.md:23`, `passphrase.rs:97-99`, 19 `tests.md:96` | The docs said a stuck random source returns `Rng`; six copies of 4,146 of the 7,776 words score 4 and are returned | Fixed: docs and comment say a stuck source is not detected in general; `Rng` only on a failing source, 8 rejected values for one word, or 4 refused passphrases. Not chosen: refusing any repeated word (a change to key generation that no AC asks for) |
| 2 | Medium | Spec-Gap | `it_metadata_bombs.rs:178-186` | The memory check could never fail (the kernel keeps `memory.peak` within `--memory`) | Fixed: peak within the job's memory limit plus 64 MiB guard slack (measured 2,062 MiB against 2,048 MiB); six cases pass |
| 3 | Medium | Performance | `passphrase/tests/generate.rs:100-137` | AC-3 runs zxcvbn twice per passphrase | Not fixed: the second check is AC-3's own assertion; the WASM leg runs the 35 tests in 30 s and native AC-3 takes about 20 s |
| 4 | Medium | Spec-Gap | `vault_core_api.md:69`, `LICENSE.md` | The CC BY attribution has no consumer | Backlog `apps-show-third-party-attributions` |
| 5 | Low | Bug | `it_metadata_bombs.rs:199-205` | "No metadata" passed on an empty chunk list | Fixed: exactly one `VP8 ` or `VP8L` chunk |
| 6 | Low | Maintainability | `it_metadata_bombs.rs:123,137`; `host.rs:155-157` | `memory.peak` counts per container, not per request | Fixed in 10 `tests.md` (the measurement note says so) |
| 7 | Low | Spec-Gap | `tree_ops.rs:74-91` | The repeated-revision rule held per answer, not per call | Fixed: one revision named for two hashes across chunks is refused; the same pair again (input repeating a hash in two chunks) is allowed; two tests |
| 8 | Low | Spec-Gap | `sync_api.md:46` | The lookup row's error column said `none` | Fixed: `ProtocolViolation{detail}` |
| 9 | Low | Maintainability | `2026-11-28_az-3866-not-run-legs.md:63`, `decoder-suite.sh:84-86`, backlog `test-suites-open-decision-convention` | Stale text about D10 and the open-decision cases | Fixed |
| 10 | Low | Performance | `it_metadata_bombs.rs:129-153` | A `hello` over 5 s reads as a restart; the worst case passes nextest's 10 min stop | Backlog `decoder-suite-host-speed-cases` |
| 11 | Low | Spec-Gap | `vault_core_api.md:23` | The contract row named one cap and the signature `-> String` | Fixed: both caps, `Result<String, VaultError>` |
| 12 | Low | Maintainability | `passphrase.rs:42` | "A changed file fails the build" overclaimed | Fixed: the layout fails the build, a changed word the pinned SHA-256 |
| 13 | Low | Maintainability | `passphrase/tests/word_list.rs:37-99` | 60 lines of hand-written SHA-256 | Fixed: the workspace `sha2` as a dev-dependency (one `Cargo.lock` line; `audit.sh` and the licences leg pass) |
| 14 | Low | Performance | `passphrase.rs:44` | The `u32` offset table could be `u16` | Not fixed: no size budget; the table is the simpler code (11 KB gzip) |
| 15 | Low | Security | `passphrase.rs:158` | Returns a plain `String` | Recorded: contract open point 10 (decided with the exports, E-29/c10) |
| 16 | Low | Spec-Gap | AZ-4008 flagged concern row, spike "Result in short" | Stale text | Fixed |

## Checked and fine

- No reader or producer of `RevisionRef.size` is left in `src/` (desktop, wasm, mobile, web, Dart, Kotlin); the server's lookup wire, OpenAPI `RevisionMatches` and the client type match; hashes are compared as bytes, an empty answer passes, bodies are capped at 16 MiB, the refusal logs only the rule.
- The decoder cases cannot pass vacuously on a missing cgroup file or an unchecked reply; restart exactly on a limit failure; no fixed sleeps; the production flags are asserted at start.
- The word lookup is in range (word 0 `abacus`, word 7,775 `zoom`), the draw is unbiased, refused candidates and indexes are zeroized, the joined buffer never reallocates, the work for a stuck source is bounded; AC-4 is met as written (777,600 word draws).
- D9 lengths: 160/161 bytes, 181/182 with a `file_id`; the docs agree.
