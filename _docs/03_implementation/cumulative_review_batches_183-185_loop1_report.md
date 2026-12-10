# Cumulative review, batches 183-185 (loop 1)

**Date**: 2026-12-10
**Range**: after `56ddb07` (batch 182) through the commit of batch 185
**Batches**: 183 (AZ-3915 tray and autostart), 184 (AZ-3882, AZ-3884, AZ-3886 settings-window trials, documents only), 185 (AZ-4611 resend of a saved batch)
**Verdict**: PASS (no findings)

## Cross-batch checks

- **One canonical path.** The replay of a saved batch exists once, in sync-core; the desktop worker's copy is gone, with the check of the answer's length it lacked. Programs are started through `launch` only, COM apartments through `windows_com` only.
- **Two hosts, one rule.** Desktop and phone both keep a file pending when the server answers `upload_session_gone`, and upload it in the same run.
- **Contracts.** `sync_api` 1.7.0 (`resume_batches` takes no resolver). `ipc_schema`, the UniFFI surface and the server are unchanged.
- **Privacy.** No new log line carries a path, a file name or an address with a code.
- **Dependencies.** Batch 183 only: `tray-icon`, `ksni` (licence exception), `zbus`. None in 185.
- **File length.** No touched file passes the cap of 500 lines.

## Carried items

- The daemon binary does not start the tray yet (AZ-3669).
- Windows: focus after a dialog, NVDA and Narrator (N11).
- A batch answer older than 48 hours: `_docs/02_tasks/backlog/hygiene.md`.
