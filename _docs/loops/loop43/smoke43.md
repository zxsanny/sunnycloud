# Smoke — loop 43

SMOKE: PASS (agent-verified)

The round changes no screen and no route. The built page was opened in Chromium: page and text colours are right for a light and
a dark system, and for a theme chosen against the system (4 of 4).

## Gates before the commit

- `rust-lint.sh`: passed
- Web: types, lint and all 1,676 unit tests passed
- The two unsteady server tests: 50 of 50 each, 16 runs at once
- Server suite on rig (2026-12-26): 4,984 of 4,997 passed; 12 failed and 1 timed out while the machine was overloaded and hot. Repeated
  five times each on a calm machine, 12 of the 13 passed every time. The 13th (`a_file_the_main_server_lost_…`, once in five) waited
  a fixed time: it and the other tests of `lent/program.rs` now wait until the program has no work left. 10 of 10 passed with
  24 at once, 4 of 4 on a single core. The full suite was not run again after this change to one test file.
- Coverage: 86.88 %, every critical path above its floor
- The picture-size test (1 s limit): 5 of 5 on the cool processor
