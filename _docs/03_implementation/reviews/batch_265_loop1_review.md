# Code Review: batch 265 (loop 1)

**Scope**: AZ-4521 part 6 | **Level**: medium | **Verdict**: PASS

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | High (Bug) | `21/src/config.rs` | Replica URL did not parse | Fixed, unit test added |
| 2 | Low (Test) | `pipeline_data_servers.rs` | The restart is not pinned to the middle of a byte range (timing); the end state (held once, nothing missing) is asserted | Accepted: 21's `copy/outages.rs` pins a cut range |
| 3 | Low (Maint) | `21/src/config.rs` | `data_server_tick` floor is 100ms in production too: a mistyped value sends check-ins 10 times a second | Accepted: the default is 1m; the operator sets the value |
| 4 | Low (Maint) | `root/data_server_role.rs` | `role()` repeats the receiver's `state_root/<id>` rule for the standby folder | Accepted: both read the same `state_root()`; noted for the next change there |
