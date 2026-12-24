# Upload link: a link to a folder that only accepts files

**Task**: AZ-4787_upload_link_folder
**Name**: Upload link on a folder
**Complexity**: 3 points
**Dependencies**: AZ-3696, AZ-3697, AZ-3698, AZ-3699, AZ-3701
**Component**: 06 sharing, 11 http_api
**Tracker**: AZ-4787
**Epic**: AZ-3619

## Problem
A share link points at one file and only lets a visitor download it (`PgShareService::check_target` refuses folders). The owner of
a folder cannot ask a person without an account to send files into it.

## Outcome
The owner creates, lists and revokes an upload link on one of their own folders. This task covers the link; AZ-4788 receives files.

## Acceptance Criteria
**AC-1**: Given a live folder of the owner, when they create an upload link with an expiry, an optional password and a total size
limit, then the token is shown once and only its hash is stored.
**AC-2**: A file, the account's root folder, a vault folder, a folder inside a vault, a deleted folder and another account's folder are refused. A folder with a live upload link cannot become a vault.
**AC-3**: A visitor who opens the link sees the folder's name, the expiry and the space left on the link, and nothing about the
folder's content or its owner.
**AC-4**: An upload link never opens a download route (content, thumbnail), and a download link never opens an upload route.
**AC-5**: Missing, expired, revoked and deleted-folder links answer the same way as missing download links (AC-12). A revoke works
within 5 s.
**AC-6**: The password and invalid-token limits of download links apply (AC-20). Creating a link is session-only (AC-57).
**AC-7**: Existing download links keep working after the migration.

## Tests
Own logic: the target rules (AC-2), the separation of the two kinds (AC-4), the uniform answers (AC-5), the kept links (AC-7).

## Code sections
- `src/components/06_sharing/src/`: `service.rs` (create, list, revoke), `public.rs` (`open_link`, `target_of`), `content.rs`,
  `share_repo.rs`, `lookup_repo.rs`; table `share_links` (`20261106190000_create_share_tables.up.sql`), changed by a new migration.
- `src/components/11_http_api/src/registry/sharing/`; the OpenAPI file and its generated web types.

## Constraints
- Follow ADR-027 (written before code, with an independent second opinion).
- Extend the existing link service and table. No second token, password or limit mechanism.
- A link always has a total size limit, 10 GiB unless the owner sets another, and at most 10,000 files.
- The password grant of an upload link lasts until the link expires, at most 24 hours.

## Out of scope
Receiving files (AZ-4788), the screens (AZ-4789), download links to folders, links to vault folders.
