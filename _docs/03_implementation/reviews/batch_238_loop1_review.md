# Code Review Report
**Batch**: AZ-4680 | **Date**: 2026-12-17 | **Verdict**: PASS

## Findings
None.

## Checked
- **Order of locks**: a write of a member takes the account rows, then the owner's account lock, then the share row. `grant` and
  `end` take the same lock before the share row, so no two of them wait for each other. 02 takes the same lock again later in
  its write; PostgreSQL counts that as the same holder.
- **Fairness**: the account lock is a queue. A call of the owner that waits for it comes before every write that asks later.
  The test lets one write run, starts the owner's call, then a second write, and expects the second one to be refused.
- **What the owner pays**: ending a share now waits for at most the write that runs and those that were already waiting. The
  owner's own writes use the same lock, so `grant` and `end` also wait for those. All of them are short transactions; no upload
  holds the lock while bytes arrive.
- **Late save to a file shared on its own**: the target is always the shared file, whatever revision the request names, so the
  answer is the same for a foreign, an old and a random revision id. Nothing can be learned from it.
- **The copy stays private**: the owner's content is kept beside the file, outside the share, and the answer names the shared
  file and not the copy. The change feed of the owner still gets the copy.
- **Folder shares**: unchanged. The file of a revision is looked up as before.
- **Contracts**: `user_shares.md` 1.5.0 and `commit_service.md` 1.9.0 say what the code does.

## Open for later tasks
- The editor page (AZ-4679) must not say that the copy is "beside" the file when the file was shared on its own.
- Blocking or deleting an account can wait in the same way behind that account's running writes. Read in the code, not tried; it is
  older than sharing.
