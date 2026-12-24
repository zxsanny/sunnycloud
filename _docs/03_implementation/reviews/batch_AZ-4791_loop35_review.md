# Code Review Report
**Batch**: AZ-4791 | **Date**: 2026-12-24 | **Verdict**: PASS_WITH_WARNINGS

## Findings
| # | Severity | Category | Where | What |
|---|----------|----------|-------|------|
| 1 | Low | Performance | `limits/layer.rs` | four slow senders can hold the places of large finishing requests for up to 60 s; accepted, see the security report |

## Found and fixed during the review
| # | Severity | Category | Where | What |
|---|----------|----------|-------|------|
| 1 | Medium | Bug | `sync-core/tests/connect_negotiation.rs` | expected the old limit of 16 MiB for an answer |
| 2 | Low | Style | `progress.rs`, `flush.rs` | overlong comments |

## Checked
- A checkpoint that fails gives its pieces back; the next one writes them.
- Bits and hashes of a block are always written together, so a late write can forget a block but never mark one without its hash.
- The pieces are written under the lock of the session row, after the check that it is open and not expired.
- Contracts, data model and the key table say the same as the code.
