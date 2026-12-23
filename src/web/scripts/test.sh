#!/usr/bin/env bash
# The unit tests on Bun: `bun run test` runs all of them, `bun run test <file or vitest option>...` only what it names.
# One vitest process holds at most 4 threads (18 in one process hang under Bun 1.4.5), so the whole suite is split over
# one process per 4 CPUs, at most 4: 16 threads, below the limit of 18 (_docs/00_problem/restrictions.md).
set -euo pipefail

cd "$(dirname "$0")/.."
vitest=(bun --bun node_modules/vitest/vitest.mjs run --reporter verbose)

shards=$(($(getconf _NPROCESSORS_ONLN) / 4))
[ "$shards" -le 4 ] || shards=4
if [ $# -gt 0 ] || [ "$shards" -le 1 ]; then
  exec "${vitest[@]}" "$@"
fi

pids=()
for shard in $(seq "$shards"); do
  "${vitest[@]}" --shard "$shard/$shards" 2>&1 </dev/null | sed -u "s|^|[$shard/$shards] |" &
  pids+=("$!")
done
failed=0
for i in "${!pids[@]}"; do
  wait "${pids[$i]}" || { echo "[test] FAILED: part $((i + 1)) of $shards" >&2; failed=1; }
done
[ "$failed" -eq 0 ] && echo "[test] OK: all $shards parts passed"
exit "$failed"
