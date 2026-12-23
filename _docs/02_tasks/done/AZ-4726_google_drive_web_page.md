---
kind: queue-item
order: 555
source: operator, chat 2026-12-19 (Google Drive import), decomposed from google-drive-import.md
origin: operator
severity: medium
depends_on: [AZ-4722, AZ-4723, AZ-4725]
status: done
tracker: AZ-4726
epic: AZ-4721
created: 2026-12-19
loop: 10
branch: dev
---
# AZ-4726 Google Drive import: web page in Settings → Import

**Component**: 16 web
**Complexity**: 5 points

## Outcome
1. **Connect**: "Connect Google Drive"; back from Google, "Connected as name@gmail.com". With no Google client on the
   server, the page says the server owner has not turned Google Drive import on.
2. **Choose**: whole Drive or chosen folders, "Include files shared with me" (off), the target folder (default
   "Google Drive"), the space check result before Start.
3. **While it runs**: the progress card (files, bytes, time left) from the realtime frame of AZ-4725; Pause, Resume,
   Cancel; the Skipped list with reasons. The page can be closed; the copy goes on.
4. **Done**: the finish message; the "Keep in sync" switch (on); **Disconnect** with a confirmation that copied files stay.
5. "Reconnect needed" shows a Reconnect button.

## Acceptance checks
Unit tests of core logic only (vitest):
1. Each page state (not connected, connected, choosing, running, paused, done, reconnect needed, feature off) shows the
   right actions.
2. Progress comes only from realtime frames; no timer asks the server.
3. Disconnect asks for confirmation and calls the delete route once.

## Result (batch 283, loop 10)
Done for the whole Drive. "Chosen folders" (outcome 2) waits on decision D17 (`OPERATOR_TODO.md` D58): 11 has no
route that lists Drive folders; once decided, it is a task of its own. The space check shows once the run is planned,
seconds after Start (decision D4). Report: `_docs/03_implementation/batch_283_loop10_report.md`.
