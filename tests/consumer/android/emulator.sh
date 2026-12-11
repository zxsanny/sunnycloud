#!/usr/bin/env bash
# The emulator with the virtual phone that run-in-container.sh made; it ends when this process is ended.
# usage: emulator.sh [more emulator options]
set -euo pipefail
exec emulator -avd phone -no-window -no-audio -no-boot-anim -no-metrics -gpu swiftshader_indirect -port 5554 \
  -no-snapshot-save "$@" >> "$E2E_RESULTS_DIR/android/emulator.log" 2>&1 </dev/null
