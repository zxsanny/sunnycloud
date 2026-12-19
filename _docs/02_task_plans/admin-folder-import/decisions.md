# Decisions: admin folder import (loop 9)

## D1 Where the import's logic lives — settled by the docs
- **Settled by** `_docs/02_document/components/12_operator_cli/description.md:5` ("call **one** business operation per
  command") and `:7` ("no business rules in this crate (grep tests enforce …)"). The per-file plan (skip, new revision,
  clash, space check) is a business rule, so it is not in the CLI crate.
- **Owner:** 03 transfer, which turns bytes into revisions and already uses `TreeReader`, `TreeCommit`, `QuotaAdmin::view`
  (`_docs/02_document/module-layout.md:41`). New additive port `FolderImport` in `contracts/src/transfer/import.rs`:
  `plan` (resolve or create the target, refuse a vault, read what is there, space check) and `import_file` (start,
  blocks, commit with `client_mtime`, `import_hint: true`, device "import"). The CLI walks the folder, loops
  `import_file` and prints progress, as `scrub run` does (`12_operator_cli/description.md:59`,
  `src/server/src/scrub_commands.rs:41-60`). The planner is a pure function, unit-tested.
- **Second opinion:** run (independent Opus agent, 2026-12-19). It reached this placement from the same citations; the
  session's first draft had leaned to the CLI crate and changed.
- Undo: move the module to its own crate; nothing stored depends on where it lives.

## D2 Skipping an unchanged file — auto-applied
Same path, same size and the same modification time to the second: skipped without reading it (the quick check rsync
and rclone use). A different size or time: uploaded; equal content then makes no revision (commit rule,
`_docs/02_document/data_model.md:214`). Replaces "same size and hash" of the queue item, which would read all 400 GB on
every re-run. Reversible: yes. If wrong: nothing (a changed file with the same size and time to the second stays as it
was; a re-run with a touched file fixes it). Standard: rsync/rclone default. Undo: compare the hash as well.

## D3 Links — auto-applied
No symbolic link is followed; each is skipped with the reason "a link". Simpler than following links inside the folder;
rclone downloads hold none. Reversible: yes. If wrong: nothing (the link is listed). Undo: follow links that stay inside.

## D4 Space check — auto-applied
Before any write: new bytes > limit − used refuses the run (the person's open reservations are not counted, so an
interrupted run does not block its own re-run). Each file's quota reservation at upload start stays the real gate; a
refusal there mid-run stops the run with the files so far kept, and a re-run continues. Reversible: yes. Standard:
the existing reservation. Undo: count reservations too.

## D5 Names that differ only in case — auto-applied
Names are matched by the tree's `name_key`. Two source files whose names collide under it: the first in walk order is
imported, the other skipped as "the same name as <other>". Reversible: yes. If wrong: nothing (listed).

## D6 Tests — per owner rule
Unit tests of the planner only (owner, 2026-12-02: only our own core logic is tested). The 12 doc's per-command
fake-port test (`12_operator_cli/description.md:138`) is not written for this command.
