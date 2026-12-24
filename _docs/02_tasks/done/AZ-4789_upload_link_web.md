# Upload link: dialog for the owner and upload page for the visitor

**Task**: AZ-4789_upload_link_web
**Name**: Upload link in the web app
**Complexity**: 5 points
**Dependencies**: AZ-4787, AZ-4788
**Component**: 16 web_app
**Tracker**: AZ-4789
**Epic**: AZ-3632

## Problem
The server side of upload links needs a screen for the owner and a page for the visitor.

## Outcome
The owner makes an upload link from the folder's share dialog. The visitor opens it, drops files and sees them arrive.

## Acceptance Criteria
**AC-1**: The share dialog of a folder creates an upload link (expiry, optional password, total size limit), shows it once with a
copy button, and lists and revokes existing ones. A vault folder offers none and says why.
**AC-2**: The visitor's page works without sign-in. It shows the folder's name, the expiry and the space left, and takes files by
drag and drop or by a file picker.
**AC-3**: Every file shows its progress and its end: received, or failed with the reason in plain words and a way to try again.
**AC-4**: After a lost connection an upload continues by itself. After the page is closed, the link opened again and the same file
picked again, it resumes.
**AC-5**: The page shows nothing about the owner or other files, and takes the token out of the address bar as the download page does.
**AC-6**: An expired or revoked link shows the "not available" page, also when it ends during an upload.
**AC-7**: The dialog says that received files are not checked for viruses, that they sync to the owner's computers, and that the
folder's name is shown. The version history says "Received through an upload link".
**AC-8**: While all upload places of the link are taken, the page waits and tries again; it stops at the first "not available".
**AC-9**: The page works in a phone browser and by keyboard only.

## Tests
Component tests for the dialog and the page states (AC-1, AC-3, AC-5, AC-6). One browser test of the whole path: create a link, open
it signed out, send a small and a large file, find both in the folder.

## Code sections
- `src/web/src/pages/files/ShareDialog.svelte` and `pages/files/share/`; `src/web/src/pages/SharePublicPage.svelte` and `pages/share/`.
- `src/web/src/lib/transfer/`: the upload engine picks its routes with `treeOf(api, shareId)`; a link becomes one more target.

## Constraints
- Reuse the upload engine, the password gate and the "not available" page. No second upload engine.
- The resume record in the visitor's browser holds no token.

## Out of scope
Making upload links from the phone or desktop apps, own logo or colours on the page, sending folders.
