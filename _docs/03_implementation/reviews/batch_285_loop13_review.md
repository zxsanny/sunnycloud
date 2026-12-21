# Code Review Report
**Batch**: 285 (AZ-4733) | **Date**: 2026-12-21 | **Verdict**: PASS_WITH_WARNINGS

Scope: the whole diff of AZ-4733: contracts, config, 04 `shared_space.rs`, 07a, 03 `stage.rs` and `import/mod.rs`, 07, 11, 12
wiring, the web meter, account card, Quotas tab and error texts, deploy examples, the local stack scripts, docs.

## Findings
| # | Severity | Category | File:Line | Title | Result |
|---|----------|----------|-----------|-------|--------|
| F1 | Low | Bug | src/web/src/pages/admin/QuotasTab.svelte:234 | "Everyone else uses the default quota" also with a shared space | Fixed, with a test |
| F2 | Low | Style | src/web/src/pages/account/StorageCard.svelte:60 | "Need more space? Ask your administrator" beside space nobody can hand out | Fixed: shown only with a limit |
| F3 | Medium | Architecture | 07a_quota/src/ledger.rs (D1) | One person without a limit can fill the space of everybody | Accepted: the owner's model; a limit can be set per person |
| F4 | Low | Architecture | 04_blobstore/src/writer (D3) | `blob_preallocate = false` does not hold the space of a running upload | Accepted: not the default |
| F5 | Low | Maintainability | 07_admin/src/user_admin.rs | A quota view, and so disabling an account, fails when the blob volume cannot be read | Accepted: the server is not ready then either |

F1 and F2 were found on the running local stack (smoke walk), not in the diff.
