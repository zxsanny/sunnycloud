# Code Review Report
**Batch**: AZ-4746 to AZ-4752 | **Date**: 2026-12-22 | **Verdict**: PASS after fixes

Whole change read, and once more by an independent agent that had only the specs and the code, with two questions: can a file be
lost, can wrong or foreign bytes or data reach anybody. Against the seven specs, ADR-014, ADR-015, ADR-019, ADR-023, D66 to D72.

| Rule | Where it holds |
|---|---|
| A file leaves only after the proof for this very move | `move_repo::leave`: owners, computers, file and copies locked, every condition read again |
| The file is deleted only after the mark is committed | `Mover::finish`, `MovedOutFiles::drop_file`; `settle` takes the mark back from what is still here |
| The last copies are never ordered erased | `only_copies!` in the limit and removal statements; `mark_absent` before either |
| No byte goes out before its chunk is authenticated | `LentPieces` under `OpenedBlob::read_chunk`, in reads and in the relay |
| No key, name or account reaches a lent computer | frames carry the file's random id, offsets and lengths |

## Findings of the independent review

| # | Severity | Finding | State |
|---|---|---|---|
| 1 | Critical / Data loss | Copies were protected only for files *marked* as moved. For a file that is damaged, or absent because an older database was restored, a removed computer or a lowered limit could erase the last copies | fixed: damaged files count the same, and the server looks for the files on its disk before it orders such an erasing |
| 2 | High / Availability | A computer that sends one byte every nine seconds stopped the whole minute step, and with it bringing files back | fixed: a read has an end, a check has 15 s, files are wanted back before checks |
| 3 | High / Availability | Files coming back were staged without looking for room; ten that do not fit hid smaller ones that do | fixed: room for the file twice, smallest first |
| 4 | Medium / Bug | Files held by a computer that is off were chosen to leave and held up others for a day | fixed: only computers with an open reading connection count |
| 5 | Medium / Security | One person with two computers could prove a copy on one while the other fetched the file | fixed: no hand-out while the file is being proven |
| 6 | Medium / Bug | Weekly checks could starve behind one computer that cannot be read | fixed: computers take turns |
| 7 | Medium / Availability | Many downloads from slow computers could take all threads that read files | fixed: at most 64 wait, and 8 transfers to data servers |
| 8 | Low, four cases | no lock on the computer while a file leaves; a copy once over the limit never counted again; a file that came back between two looks was marked missing; a mark that could not be taken back stayed until a restart | fixed |
| 9 | High / Bug | Found by the real run: Caddy passed only the live-updates address as a WebSocket, so the reading connection, and the replication tunnel of data servers since AZ-4518, could not open behind it | fixed in the three Caddyfiles, checked with a real Caddy (502 before, 101 after) |
| 10 | Low / Bug, older than this loop | An offer cancelled right when its staging file was made left that file behind (`stored::install` failed once in a full run) | fixed: the file is made together with its guard |

Every fix that guards against losing a file has its own test (`tests/lent/last_copies.rs`, `reading/tests.rs`, `stored/moved.rs`).

Accepted: `server/src/root/domain.rs` is slightly over 500 lines; two people who work together can
still pretend to hold two copies, which no question can tell.
