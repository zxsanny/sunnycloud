# Code Review: batch 255 (loop 1)

**Scope**: working tree for AZ-4518 part D2b (standby adapter, names in the bundle)
**Level**: medium
**Verdict**: PASS after fixes

| # | Severity | File | Finding | Outcome |
|---|----------|------|---------|---------|
| 1 | High (Bug) | `standby/pg.rs` | The passfile was rewritten only at start, base copy and slot probe, so a standby reconnecting after a password rotation used the old password until the next probe | Fixed: refreshed at every step; proved with a rotation on the throwaway pair |
| 2 | Low (Bug) | `standby/pg.rs` | A cut between removing the old copy and renaming the new one threw away a finished base copy | Fixed: a `.new` with `standby.signal` is put in place |
| 3 | Low (Maint) | `standby/pg.rs` | The standby was killed with the process, so each restart ran crash recovery | Fixed: `PgStandby::shutdown()`; the run loop calls it (AZ-4521) |
