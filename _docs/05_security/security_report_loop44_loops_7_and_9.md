# Security review — loop 44: live data server status (AZ-4554) and folder import (AZ-4718)

Both were merged on 2026-12-19 before their planned review. Reviewed as the code stands on 2026-12-26.

## Findings

| # | Severity | Where | Finding | Status |
|---|----------|-------|---------|--------|
| 1 | Medium | `src/server/src/import_commands.rs` `write_one` | The walk lists links and skips them, but each file was opened later by its path. Whoever can write in the source folder could put a link in place of a file or folder in between, and the import would copy what it points to (in the one-off api container also a mounted secret) into the person's files; a named pipe would hold the run for ever | fixed: `import_source::open_file` opens level by level with `O_NOFOLLOW` and `O_NONBLOCK` and takes only a regular file |
| 2 | Low | the same file, `summary` | A skipped name was printed as it is, so a file name could send commands to the operator's terminal | fixed: `import_source::printable` |
| 3 | Info | `folder_import.md` rule 3 | The contract said reservations are ignored; since AZ-4733 they count as used | contract corrected (1.1.0) |

## Checked, no finding

- **AZ-4554**: rows go only to an admin (21 checks `Actor::Admin` on every look), after a session check on every look; a role
  change ends the sessions in the same transaction; a row holds no token, code, hash or key; nothing from the client reaches SQL.
  Each repeated `Watch 1` is one list read (known, owner decision 7 of `realtime.md`).
- **AZ-4718**: the source is only read; a target or folder in a vault is refused; the space check comes before any write and the
  reservation of each upload stays the real gate; planned names pass `validate_name`, so none holds `/` or is `..`; what is logged
  names a folder id and a size, never a file name; the run is in the activity log.
