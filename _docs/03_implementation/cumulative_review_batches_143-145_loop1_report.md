# Cumulative Review, batches 143-145, loop 1

**Batches**: 143 (`cbed051`: AZ-4400, AZ-4401, AZ-3866, AZ-4008), 144 (`ef53e98`: AZ-4402), 145 (D11, D13, D10, D9) | **Date**: 2026-11-29 | **Verdict**: PASS_WITH_WARNINGS (no Critical or High; 2 Medium, 8 Low; all fixed or moved to a task)

One read-only pass over all seven phases on the union of changed files, weighted to cross-task consistency and
architecture; every finding checked against the code by the parent.

## Findings

| # | Severity | Category | File:Line | Title | Outcome |
|---|----------|----------|-----------|-------|---------|
| 1 | Medium | Maintainability | `sync-core/src/error.rs:63-65` (143), `.github/workflows/ci.yml:538-539` | The local CI-parity gate skipped the Kotlin binding-drift check; batches 143 and 144 were committed with a stale `sync_core.kt` (unpushed, so CI never saw it) | Fixed: batch 145 regenerated the bindings; `_docs/04_deploy/ci_cd_pipeline.md` § Local pre-push checks (agent) lists the gate whenever a UniFFI surface or its doc comments change; the batch 145 CI-parity ran it |
| 2 | Medium | Spec-Gap | 09 `description.md:114`; `worker/src/slot_loop/*.rs` | Worker lines carry none of 09 §8's fields (`job_id`, `kind`, `attempt`, `slot`, `err_code`); the decoder side has them since 144 | Remediation task AZ-4405 |
| 3 | Low | Spec-Gap | `sync_core_proto.md`, `sync_api.md` | Versions not bumped for the D11 change | Fixed: 2.0.0 and 1.5.0 with history rows |
| 4 | Low | Spec-Gap | `sync_api.md:46`, 13 `description.md:30`, 13 `tests.md:217` | Lookup error column `none`; ST-13-3 without the lookup case | Fixed |
| 5 | Low | Maintainability | `scripts/ci/README.md:92`, `decoder-suite.sh:84-86` | Stale "today the IT-10-20 metadata bomb" | Fixed |
| 6 | Low | Maintainability | `passphrase/tests/word_list.rs:51-100` | Hand-written SHA-256 | Fixed (workspace `sha2` dev-dependency) |
| 7 | Low | Spec-Gap | `vault_core_api.md` licence duty; AZ-4008 risk row | Attribution has no consumer; stale row | Backlog `apps-show-third-party-attributions`; row closed |
| 8 | Low | Maintainability | `components/02_tree/src/error.rs:16,40,53-63` | `TreeError::EditedSince` maps `edited_since` without `current_revision`; only a test builds it | Backlog `tree-error-edited-since-test-only` |
| 9 | Low | Maintainability | `contracts/src/tree/model.rs:68,75` vs `sync-core-proto/src/tree.rs:66` | `RevisionRef` names two shapes (server revision list, client lookup item) | Fixed in `sync_core_proto.md` (pairing with the server's `RevisionMatch` named) |
| 10 | Low | Maintainability | backlog `sync-lookup-answer-membership-check.md` | Done but still in `backlog/` | Moved to `done/` |

## Checked and fine

- D11 wire, server SQL (`= ANY`, one row per revision), download size from `get_revision`; no hand-written reader of `RevisionRef.size`.
- Generated files: the Kotlin diff covers both UniFFI changes; `openapi.json` and `schema.d.ts` regenerated together in 143; no server surface changed in 144 or 145; no sqlx query changed.
- AZ-4400 chain agrees end to end; Kotlin's `SyncException` is flat, mobile never deletes with a base.
- No new crate edge or module cycle; `job_span` lives in `shared/`; vault-core imports no sunnycloud crate; no changed hand-written file over 500 lines; no `unwrap()` in changed production code; Arrange/Act/Assert in new tests.
- Earlier open items (`worker-timer-config-ranges`, the `Busy` refusal note of 144) do not interact with batch 145.
