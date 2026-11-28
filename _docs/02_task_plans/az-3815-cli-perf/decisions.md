# AZ-3815 decisions

## D3: The janitor scheduler holds up to 8 database connections; AC-4 allows 2

**Label**: needs attention (changes runtime behaviour of every janitor; the first draft and the second opinion differed).

**Evidence**
- AC-4 of `_docs/02_tasks/todo/AZ-3815_cli_acceptance_perf_security.md:53-56` and `components/12_operator_cli/tests.md:226`: "the scheduler uses at most 2 database connections", under an idle Given (20 accounts, no traffic); the task's constraints call PT targets proposed (`:108`).
- Measured (`src/server/tests/scheduler_overhead.rs`, real scheduler and PostgreSQL 18, production intervals, 600 s): 8 connections at once at 300 s and 600 s, where 8 janitors fall due together; idle cycle p95 1.7 ms; at most 4 statements per idle cycle. Reproduced 2026-11-27.
- `src/server/src/janitor/engine.rs:29-30`: one loop per janitor, janitors run concurrently by design; `:125` re-times each loop from its wake-up (start times drift later each cycle). `_docs/02_tasks/done/AZ-3792_janitor_scheduler.md:25,29`: a janitor never overlaps itself; the scheduler opens no connection of its own.
- Cycle budgets: account delete 5 s at a 5 s interval, GC 30 s, scrub 30 min (`src/shared/config/src/table.rs:185,204,206`; `07_admin/src/config.rs:6`). AC-27 (`acceptance_criteria.md:89`): an account deletion finishes within 15 min.
- The sqlx pool counts a connection on its way back as in use (`src/components/07_admin/tests/admin_perf/listing.rs:5-6`), so pool size reads up to one high per unit of work; PT-07-1 counts connections in use from `pg_stat_activity` instead.

**Options**

| | A: spread start times | B: 2-slot limit on cycles | C: change the limit |
|---|---|---|---|
| What changes | Each janitor's first cycle gets a fixed offset (its position × shortest interval / 13, at most about 1 s), and its loop keeps a fixed schedule instead of re-timing from each wake-up; PT-12-2 counts connections in use | A 2-permit semaphore held around every janitor cycle | AC-4 and tests.md: no connection limit, or "one per running janitor" (13 at most); no code change |
| Reversible | yes (in-process timing) | yes | yes (docs) |
| If it is wrong | an arithmetic bug makes a janitor run too often (load, no data harm) or never (late and silent: reservations not released, deletions stall) | long cycles (purge 5 s, GC 30 s, scrub up to 30 min) make every other janitor wait; account deletion can pass AC-27's 15 min | 8 connections in use every 5 min at idle |
| Standard | existing engine; tokio's missed-tick `Skip`; spread start times as Prometheus and systemd do | common semaphore | none needed |
| Cost | idle: 1 connection in use; under load as today (at most 13 of 50); first cycles up to about 1 s later | 2 connections at most, also under load; timeliness of all janitors | 0 code; the bound as written is dropped |
| Manual steps | none at deploy; engine docs, PT-12-2's step clock and its connection count change | none at deploy | owner edits the AC |

**Second opinion**: an independent agent (not told the options) chose A and rejected B for the AC-27 risk and C because a small fix meets the limit as written. The first draft (the worker that measured it) proposed B. The session now recommends A.

**Decision**: A, the operator, 2026-11-28 ("Spread start times").

