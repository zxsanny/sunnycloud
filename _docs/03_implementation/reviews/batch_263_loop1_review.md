# Code Review: batch 263 (loop 1)

**Scope**: AZ-4521 part 4 | **Level**: medium | **Verdict**: PASS

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | Low (Bug) | `21/src/config.rs` | Replica socket folder not percent-encoded in the URL | Fixed |
| 2 | Low (Spec-Gap) | `command_config.rs` | Freeze commands require the main address | Documented in the command surface |
