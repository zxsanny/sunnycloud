# Cumulative Code Review

**Batches**: 290-292 (AZ-4739 to AZ-4745, computers of members keep encrypted second copies) | **Date**: 2026-12-22 | **Verdict**: PASS

Commits reviewed: 1eadbb29, bdcfff95 and the commit of batch 292 (union of their source files; the batch reviews covered
Phases 1 to 5, this one Phases 6 and 7 across the batches).

## Findings

None open. What the batch reviews found is fixed in the batches.

## Checked across the batches

- **One answer per question**: "may this computer have this file" is asked in one place for a hand-out (`HAND_OUT`), one for
  a claim, one for a repair (`REPAIRABLE_BY_LENT`); each binds the machine of the token and asks for `state = 'joined'`.
- **The life of a copy**: assigned, handed out, claimed, proven, gone, ordered erased, erased. `copies_lost` is the only way
  back from proven besides an unanswered or wrong question, and the repair intake uses it, not a statement of its own.
- **Two senders, one intake**: a data server and a lent computer share the staging, the one-offer lock and the decision;
  only the right to offer and the length check differ. The sender's side (`copy/send.rs`) is shared the same way.
- **Contracts**: `storage_machines.md` lists every operation the registry has; the OpenAPI file, the web client and the
  program's link agree with it (drift check, and `pipeline_storage_machine` runs the real program against the real server).
- **Configuration**: every new key has a default, is in the table once and is read by the group that needs it.
- **Architecture**: 21 reaches files only through the ports of 04, 11 reaches 21 only through `contracts`; no new cycle; every
  `run_system` file is on the allow list.
