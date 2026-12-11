---
kind: queue-item
order: 900
source: found in passing
origin: agent
severity: medium
depends_on: []
status: blocked
blocked_on: fewer than five entries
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
4. **Appium is in the phone test image but no test uses it** (low; batch 193). The phone tests read and tap the screens through
   `uiautomator` over adb. Every run still starts an Appium server, and the image carries Node and Java for it
   (`tests/consumer/Dockerfile`, `tests/consumer/android/appium/`, `requirements.txt`, the end of `run-in-container.sh`, the
   `screen` fixture of `conftest.py`). Check: remove them, and the Android suite still passes. The iOS harness (AZ-3983) has its
   own Appium and is not touched.
