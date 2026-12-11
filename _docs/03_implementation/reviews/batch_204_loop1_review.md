# Code Review Report
**Batch**: AZ-3668 | **Date**: 2026-12-11 | **Verdict**: PASS_WITH_WARNINGS

## Findings
| # | Severity | Category | File:Line | Title |
|---|----------|----------|-----------|-------|
| 1 | High (fixed) | Security | `control/mod.rs`, `set_server` | A token the old server had refused stayed stored and would have gone to the next server |
| 2 | High (fixed) | Bug | `sync-core/src/request/path.rs`, `credential` | A locked keyring held up the whole daemon for up to 30 s |
| 3 | Medium (fixed) | Bug | `runtime/account.rs`, `feed_loop/mod.rs` | After a suspended account became active again the daemon asked nothing until it was restarted |
| 4 | Medium (fixed) | Bug | `auth/session.rs`, `restore` | Reading the stored token could overwrite a sign-in that was going |
| 5 | Low | Maintainability | `runtime/mod.rs` | 24h between update checks is a constant, not the key the component document names (the table belongs to the shared config) |

### Finding Details
**F1**: `set_server` deletes a stored token in every state but signed in. Test: `a_token_the_old_server_refused_does_not_go_to_another_address`.

**F2**: the host is asked on a blocking thread. Own commit, contract `host_traits.md` 1.2.1.

**F3**: the feed loop ends when the account is not active, and the next try uses a new client. Test: `an_account_that_is_active_again_gets_a_new_client`.

Rules taken out one at a time, and a test failed each time: noting the account, stopping the pairs at a sign-out, asking the token store again.
