# Upload link: the server accepts files from a visitor without an account

**Task**: AZ-4788_upload_link_receive
**Name**: Files from a visitor through an upload link
**Complexity**: 5 points
**Dependencies**: AZ-4787
**Component**: 03 transfer, 02 tree, 06 sharing, 11 http_api
**Tracker**: AZ-4788
**Epic**: AZ-3619

## Problem
An upload needs an account today: the person's own (`Access::Own`) or that of a member of a share (`Access::Shared`,
`src/components/03_transfer/src/access.rs`). A visitor with an upload link has none.

## Outcome
A visitor sends files of any allowed size into the folder of the link, with resume, and can do nothing else there.

## Acceptance Criteria
**AC-1**: Given a live link, when a visitor sends a file, then it appears in the folder with an equal hash and counts towards the
folder owner's quota.
**AC-2**: A visitor can never replace, rename, delete, list or read a file. A name that is taken gets a new free name.
**AC-3**: No answer tells a visitor that a name or a content is already in the folder. The "nothing to send" answer for known
content (`shortcut::same_content`) is therefore never given to a visitor for a file they did not send themselves.
**AC-4**: An interrupted large upload resumes by the rule of AC-3 of the product (at most 16 MiB sent again). A visitor cannot see
or stop the upload of another visitor of the same link.
**AC-5**: The link's total size limit, the owner's quota and the free-space floor hold when many uploads start at the same time.
**AC-6**: After a revoke, an expiry or the deletion of the folder, no block and no commit is accepted within 5 s, and unfinished
uploads release the space they reserved: about a minute after a revoke or the expiry, up to 24 hours after the folder's deletion.
**AC-7**: One link cannot use up all open upload sessions or parallel blocks of its owner's account. (The limits count per sender
already and the link is the sender: test it, build nothing.)
**AC-8**: A received file is marked with its link, also after the link is deleted; one audit event holds link, file and the
sender's internet address.
**AC-9**: The answer to a finished upload is "received" and holds no id and no name.

## Tests
Own logic, on the real database: AC-2 to AC-7, each with a visitor who tries to break the rule. Extend the suites of 03 and 06.

## Code sections
- `src/components/03_transfer/src/`: `access.rs`, `shared.rs` (the pattern to follow), `upload.rs`, `shortcut.rs`, `put_block.rs`,
  `commit.rs`, `stage.rs`, `batch.rs`.
- `src/components/11_http_api/src/registry/shared_uploads/` is the closest existing set of routes.
- `created_by` on `revisions` is a foreign key to `accounts`, so a visitor cannot be stored there as it is.

## Constraints
- One upload pipeline: a new kind of access, not a copy of the pipeline.
- Follow ADR-027. The route opens the link again for every block; the guard in the transaction runs at each checkpoint and commit,
  as `ShareGuard` does for members.
- Tokens stay out of every log, the proxy's included.
- `/code-review` and `/security` are both needed before the loop closes.

## Out of scope
The screens (AZ-4789), e-mail to the owner about new files, a virus scan, sending folders.
