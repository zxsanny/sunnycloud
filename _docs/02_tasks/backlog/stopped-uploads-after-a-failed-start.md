---
kind: queue-item
order: 510
source: loop 35 smoke, _docs/loops/loop35/smoke35.md
origin: agent
severity: low
depends_on: []
status: ready
blocked_on:
created: 2026-12-24
scanned:
---
# A page opened while the server restarts does not offer to continue an upload

When the Files page opens a moment before the server answers, the request for the account fails and is not repeated
(`src/web/src/pages/FilesPage.svelte`, `session.load().then(() => transfer.loadStopped())`). The folder loads by itself a second
later, so the page looks right, but the banner "1 upload stopped when the tab closed" never comes until the page is reloaded. A
person then picks the file with "Upload files" and sends all of it again.

## Outcome
Once the server answers again, the account is loaded and the stopped uploads are listed without a reload.
