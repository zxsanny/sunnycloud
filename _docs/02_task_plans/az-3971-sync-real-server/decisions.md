# AZ-3971 decisions

## Applied without asking

The operator reviews this list instead of each decision. Every row is `safe to accept unread`.

| id | decided | why it is safe | undo | date |
|----|---------|----------------|------|------|
| D12 | The 409 `edited_since` body gains an optional `current_revision` member that the client maps to `EditedSince{current}` (remediation task AZ-4400). AC-3, IT-13-6 and `sync_api.md:94` already require the value and the tree port already returns it (`contracts/02_tree/tree_service.md:22`, `src/components/02_tree/src/service.rs:331-339`); only the wire carrier was missing (`sync_api.md` open point 2) | reversible: yes, an added optional member is non-breaking (`contracts/11_http_api/problem_details.md:101`) and old clients ignore it (`src/shared/error/src/client.rs:40-80`); if wrong: nothing, the delete is account-scoped (`node_repo.rs:101-107`) and the caller can already read the node's `current_revision` (`api_v1_surface.md:121`); standard: the project's problem-body extension members `need_blocks`, `reason`, `min_version` (`src/shared/error/src/problem.rs:30-47`); critical resource: none named. Second opinion: agrees (same member, plus the "hint only" rule now in AZ-4400) | revert AZ-4400's commit; the client falls back to `None` | 2026-11-28 |

## Asked

### D11: lookup answers have no `size`, the client's `RevisionRef` requires one

**Needs attention because**: it removes a field from, or adds one to, a shared contract type (`sync_core_proto` or the public API), and the first draft and the second opinion differ.
**Came up in**: implement batch 142, AZ-3971 worker, Discovered row 2 (AC-6, IT-13-14).
**Decision**: `lookup_revisions` decodes the answer of `POST /api/v1/revisions:lookup` into `Vec<RevisionRef>`, whose `size: u64` is required (`src/sync-core-proto/src/tree.rs:64-71`). The server answers `{revision_id, node_id, content_hash, client_meta}` (`contracts/11_http_api/api_v1_surface.md:122`), so every real lookup fails with `ProtocolViolation` ("missing field size"). `api_v1_surface.md:284` (open point 29) lists the mismatch: "the client side must change or the owners decide".

**Evidence**
- Readers of a lookup `RevisionRef.size` in `src/`: none. `download` takes the size from `GET /revisions/{id}` (`src/sync-core/src/download.rs:37`, `:70-72`); `mobile_backup` and `sync-core-wasm` do not use lookup.
- Producers of `RevisionRef` in tests: `src/sync-core/tests/tree_support/mod.rs:72`, `download_support/mod.rs:123`, `real_stack/large.rs:59`, `real_stack/sweep.rs:292`; generated Kotlin record `src/mobile/android/app/src/main/kotlin/uniffi/sync_core_proto/sync_core_proto.kt:1761-1810` (CI drift gate `scripts/ci/mobile-check-bindings.sh`).
- Acceptance checks that use lookup name no `size`: AZ-3971 AC-6, IT-13-14, AC-31, AC-46 (`_docs/00_problem/acceptance_criteria.md:35`, `:57`), FT-P-32, FT-P-54, AZ-3998, AZ-3982.
- Server side for adding it: `revisions.size` exists (`src/migrations/20261106130000_create_tree_tables.up.sql:44`); the change touches `src/contracts/src/tree/model.rs:74-80`, `src/components/02_tree/src/revision_repo.rs:33-37`, `src/components/11_http_api/src/registry/tree/wire.rs:111-124`, the OpenAPI snapshot and web types; a released field can never be removed (`src/components/11_http_api/src/openapi_diff.rs:1-3`).

**Not verified**: Swift bindings (none yet).

| | A: the server adds `size` to lookup items | B: the client's `RevisionRef` drops `size` |
|---|---|---|
| What changes | contracts model, lookup SQL, wire schema, OpenAPI snapshot, web types, five docs; a server deploy | `sync-core-proto` type, the Kotlin bindings regenerated, four test constructors, `sync_core_proto.md:39`, open point 29 closed |
| Reversible | costly: once released the field stays (additive-only gate) | yes: adding it back later is additive on both sides |
| If it is wrong | nothing; a second size value that a future reader could trust over the hash | nothing; a future reader that needs size gets a compile error and calls `get_revision` |
| Standard | existing mechanism (additive response member) | the contract's own default rule (open point 29: "the client side must change"), as batch 142 did for the batch commit body |
| Cost | about 15 bytes per item; a server deploy before lookups work | none at run time; a bindings regeneration at build |
| Automation | by itself after the change and deploy | by itself after the change; the bindings gate catches a missed regeneration |

**Simplest alternative**: `size: Option<u64>` on the client; it lost because the only producer would always send `None` (B with a weaker type). Per-hit `get_revision` (2,500 extra requests for AC-6) lost on cost.

**Recommendation**: B, decided by the simpler option: it follows the contract's default rule, removes a value nobody reads, and needs no server change or deploy.
**Second opinion**: differs: the first draft (the worker) proposed A; the independent agent chose B. The session now recommends B.
**Outcome**: decided 2026-11-29 by the operator: B, the client drops `size` (OPERATOR_TODO D11). Applied in batch 145 (AZ-3971 AC-6), with the membership check of backlog `sync-lookup-answer-membership-check`.

Found by the second opinion, separate from D11: `tree_ops.rs:47-63` does not check that each returned `content_hash` was one the client asked for, so a buggy or hostile server could make a phone count an asset as backed up; a membership check turns it into `ProtocolViolation` (backlog `sync-lookup-answer-membership-check`).
