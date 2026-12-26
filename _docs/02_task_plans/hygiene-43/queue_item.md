---
kind: queue-item
order: 900
source: found in passing
origin: agent
severity: medium
depends_on: []
status: claimed
loop: 43
blocked_on:
created: 2026-12-10
scanned:
---
# Hygiene: small findings that share one loop

1. **A batch whose answer was lost more than 48 hours ago makes conflict copies** (medium; batch 185). The server's
   receipt is gone (`commit_receipt_ttl`), so the replay answers `upload_session_gone` for files that were committed, and
   the host uploads them again. `contracts/03_transfer/client_protocol.md` 2.4: list the folder instead.
   `src/mobile_backup/src/backup/sink.rs`, `src/desktop/daemon/src/pair_worker/uploads.rs`. Check: after such a replay the
   folder holds one copy of each file.
2. **The Android emulator sometimes does not start** (low; batch 191, 2 of about 14 starts on 2026-12-11). The log says
   `Unable to connect character device modem: address resolution failed for ::1:<port>: Name or service not known` and the phone
   has no network. Batch 192 turned IPv6 off in that container (`tests/compose.test.yml`), so `::1` cannot be picked any more.
   Check: 20 starts in a row reach a test; then remove this entry.
3. **The web app is black and white in Chrome before 123** (low; batch 192, seen in Chrome 113 of the Android 14 image). Every
   colour comes from `light-dark()` (`src/web/src/styles/tokens.css`). The sign-in pages stay readable and work. Tailwind CSS 4
   itself needs Chrome 111 or newer; in Chrome 83 the sign-in page does not show its button. Check: decide the
   oldest supported browsers, write them into `16_web_app/description.md`, and give older ones the light colours.
4. **A new device lists every folder twice, one after the other** (medium; loop 33, AZ-4785). For 100 folders at 20 ms that is
   4.7 of the 9.7 s a first sync of 2,000 small files takes now. `first_sync/tree.rs` lists the whole tree, then `new_folder` in
   `change_applier/place.rs` lists each folder again. Check: a first sync with many folders asks for several listings at once, and
   a folder that disappears meanwhile still fails the merge as a whole.
5. **The acceptance stack does not start on rig, and says so only after 60 s** (medium; loop 40). AppArmor refuses the units'
   sandbox (`226/NAMESPACE`). `scripts/dev/acceptance-up.sh` should try one sandboxed unit first and stop with the reason, and
   offer the way the owner allowed on 2026-12-25 (N29) as an explicit setting: api and worker without the sandbox, on
   127.0.0.1 only, no decoders. Check: on rig it stops within 5 s without the setting, and ends with `up at` with it.
6. **Two server tests fail now and then under load** (low; loop 40, 24 threads; both passed 15 of 15 repeats).
   `serve_stop::sigterm_runs_the_shutdown_in_order_and_a_restart_resumes_only_the_unacknowledged_blocks` (a held long-poll
   without an answer) and `put_caps::put_block_an_exhausted_buffer_is_overloaded_for_every_session` (one connection still
   closing). Check: 50 repeats beside a full run pass, by waiting for the event and not by a longer time limit.
