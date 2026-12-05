# Batch 160, loop 1: AZ-4509

**Batch**: 160
**Tasks**: AZ-4509_takeover_design_decisions (spike: decisions and trials, no product code)
**Date**: 2026-12-04 to 2026-12-05
**Tracker**: AZ-4509 → In Testing after the commit
**Last cumulative review**: batches 155-157 (the next, for 158-160, is due after this batch)

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4509 | Done; AC-2 partly moved, AC-3 deferred | none (decision and trial task) | AC-2: the trial between the two hosts through the public proxy moves into AZ-4518; AC-3 (public-name switch) deferred with OP-8, takeover only |

## What was decided (owner, `_docs/02_task_plans/multi-machine-storage/decisions.md`)

| card | open point | answer |
|------|-----------|--------|
| D8 | OP-1 link | any number of servers ("Servers could be more, or could be only 1"); built in, over the main server's web address; BitTorrent not now (`01_solution/solution_draft02.md`) |
| D9 | OP-2 enrolment | automatic: "no manual script running for the end users"; join code from the admin page |
| D10 | OP-3 isolation on zxstation | close the gap: separate administrator, working accounts out of `docker`, `lxd` and sudo (operator need N8) |
| D11 | OP-4 keys | sealed to the data server's own key pair, versioned, a new key current only after every data server holds it (re-asked after D9) |
| D12 | OP-5 delay | 30 days; freeze at 200 files in 24 h; dated copies 37 days |
| D13 | OP-5 account deletion | erased everywhere within 15 minutes, on an explicit mark only |
| D14 | OP-6 alarms | outside check-in per machine (operator need N9) |
| — | OP-7 to OP-10 | deferred, takeover only; blocking AZ-4522 to AZ-4525 (ADR-019 Open points) |

Every card that needed attention had an independent second opinion before it was asked; each agreed with the recommendation.

Settled by the parent from the workers' findings (no owner choice: standard, cheap hardening within D8 and D11): PostgreSQL TLS inside
the tunnel with the certificate fingerprint and the replication password in the sealed bundle (T4 showed the CDN proxy ends
HTTPS); AZ-4518 owns the tunnel route and the replication login port; a new task AZ-4530 builds the admin page that D9 needs.
ADR-019 was accepted by the owner on 2026-12-05 ("Accept"); ADR-002, 006 and 014 carry an "Amended by" line.

## Trials (`_docs/03_implementation/spikes/AZ-4509_second_data_server_trials.md`)

- T1 (S1-6): a plain read of the data server's file is refused, a read through the shared Docker engine succeeds; led to D10.
- T2: ssh between the hosts, about 32 MB/s down, 25 MB/s up.
- T3: replication inside a WebSocket tunnel built from the API's own crates, on one host: 5-15 ms behind when idle, at most
  61 ms under a 350 tps burst, resumes by itself after a database restart, a recreate, or the tunnel stopping; the first
  base copy must ask for a fast checkpoint (99-187 s with the default, 8.8 s fast, for 203 MB).
- T4 (read only): the public path passes WebSocket upgrades to the API; a CDN proxy ends TLS in front of it.

## Documents changed

ADR-019 (accepted, zero or more data servers, D8-D14, open points table, contradictions C3 and C5 resolved), ADR-002/006/014
(amended-by line), decisions cards D8-D14, solution draft 02 (new), trials record (new), task specs AZ-4510 to AZ-4525,
`architecture.md`, `system-flows.md`, `interaction-risks.md`, `components/21_data_server/description.md`,
`deployment/environment_strategy.md`, `OPERATOR_TODO.md` (N4 closed, N8 and N9 added).

## Checks run

Documents only; no code changed, so no build or test run. Trial containers, volumes and tunnel processes removed.

## Code Review Verdict

See `reviews/batch_160_loop1_review.md`.
