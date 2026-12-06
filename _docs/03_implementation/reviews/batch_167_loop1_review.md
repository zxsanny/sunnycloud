# Review, batch 167, loop 1: AZ-4514 removal delay and mass-delete stop

**Verdict**: PASS (no change needed; two points moved to later specs)

| finding | severity | outcome |
|---------|----------|---------|
| The wanted list still offers files of an account in state `deleting`, so a data server can copy them and erase them again in the next removal step until the main server's purge ends | nit (Performance) | moved: spec note in AZ-4516 (exclude `deleting` accounts in `copy/source_repo.rs`) |
| Owners files keep lines for copies removed in the ordinary way; they are only compacted when the account is erased | nit (Maintainability) | moved: spec note in AZ-4520 (compact owners files when a step finds stale lines, or report their size) |

Checked and found sound:

- Erasure acts on positive evidence only: the account row in state `deleting`, or the row gone and an
  `account_deleted` audit row names it; an audit row naming a live account is ignored. It runs before every hold and
  during a stop. The owners file stays while the account is `deleting`, so a copy installed during the purge is erased
  later. The audit read goes through `sc_audit::AuditReader::export`, the one reader of `audit_log` the CI gate allows.
- "Gone" is decided by batched replica lookups by blob id (committed, or retained after replace or delete), never
  from the wanted list. A replica that is unreadable, behind, or empty while copies are held marks nothing and removes
  nothing; an unknown main clock holds removals.
- A due copy is looked up once more before it is removed; a file that is back stops waiting and stays.
- The stop counts user files only (kept copies, previews, thumbnails and transcodes excluded), within the window and
  after the last release; it is a file and survives a restart. Release and keep are methods for the operator command.
- The owners line is written before 04's `offer`, so an installed copy is never unrecorded.
- 04's `held_ids` walks installed blob files only (no staged, parked or foreign names) in id order; an unreadable
  folder is an error, never a short page. `remove_held` removes and syncs the folder.
- Waiting copies keep their installed name, so they stay counted in `held_bytes` (review finding 10 of 164-166).
- Every replica statement in system scope from a reviewed repo file; no SQL built at run time; files ≤ 320 lines.

Public repository: added lines scanned for addresses and secrets before the commit.
