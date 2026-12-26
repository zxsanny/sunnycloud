# Smoke — loop 44

SMOKE: PASS (agent-verified)

The real `sunnycloud` program, PostgreSQL 18 and a storage folder, driven by a throwaway test (not committed). It replaces the local
stack, which does not start on rig (`hygiene.md`, entry 2).

| check | result |
|-------|--------|
| IMP-1 totals add up | 9 found = 4 imported + 5 skipped |
| IMP-2 run again | 0 imported, 0 bytes read, 4 already there |
| IMP-3 one file changed | 1 imported; the same node, a new revision |
| IMP-4 limit 1 MiB | refused before any write; names 62,914,567 needed and 1,048,576 free |
| IMP-5 skips | a refused name, a case clash, two links, a locked file, each with its reason; the escape character is shown as `\u{1b}` |
| IMP-6 target in a vault | not run with the real program: planner unit test only. A target that is a file: refused, exit 3 |
| IMP-7 progress | a line every 2 s |
| IMP-8 modification time | equal to the source's |
| a device sees the files | listed over the API with a device token |

AZ-4554 (live data server status): `pipeline_realtime_data_servers` passes with the real program. The tab was not opened in a browser.

## Gates before the commit

- `rust-lint.sh`: passed
- Server package: 293 of 293 (3 skipped by configuration)
- Full suite and coverage: not run on rig for this change to one command; CI runs them on the push
- CI of `28e33491` had one failure, `blocks_that_arrive_out_of_order_are_written_in_order`: the test delayed the first request to arrive,
  not the first block. It now delays the first block: 60 of 60 on rig
