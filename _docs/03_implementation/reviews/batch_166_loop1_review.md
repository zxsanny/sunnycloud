# Review, batch 166, loop 1: AZ-4513 copy engine

**Verdict**: PASS after fixes (first pass: 2 spec gaps closed by a follow-up worker, 1 performance fix, 1 moved)

| finding | severity | outcome |
|---------|----------|---------|
| AC-4 had no production measure of the data server's volume: 04 offered no usage operation | important (Spec gap) | fixed: `StoredBlobs::volume_usage` (contract, 04 walks installed blob files only; free bytes as the writer's floor sees them); 21's `StoredSpace` gauge; tests in 04 and 21 |
| "Number waiting" for space was outside the contract (`CopyStepReport`) | nit (Spec gap) | fixed: `CopyStepSummary::waiting_for_space`; `CopyStepReport` removed |
| The engine read volume usage once per wanted-list page with a file to fetch, so a first copy walked the volume every 500 files | important (Performance) | fixed: once per copy step, later pages counted as planned (conservative) |
| One walk per step still grows with the square of the file count on a very large first copy | nit (Performance) | moved: backlog `data-server-volume-usage-at-scale.md` (skip the walk without a space limit, or keep the figure in memory) |

Checked and found sound:

- The wanted list: committed files and replaced or deleted files still retained, every kind of stored file (user
  files, previews, transcodes), never an upload in progress; answered only for an enrolled data server; the main
  server is not listed as holder while its own copy is marked unavailable.
- A file counts only after 04's `offer` installed it or a held copy passed; wrong bytes are dropped and fetched again;
  cut transfers resume from the staged length, also after a restart; staging is owner-only and keyed by data server id.
- "Waiting for key" is decided by 04's `check_held` on the replica's record before any byte is fetched.
- Outages: unreachable and refused are reported apart, with growing pauses on an injected clock.
- The data server reads its replica only; every statement in system scope from reviewed files; no SQL built at run
  time.

Public repository: added lines scanned for addresses and secrets before the commit.
