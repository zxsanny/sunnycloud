# Feature assessment — loop 50

loop: 50
feature: rust-linker-and-cranelift-trial
rounds: 1
verdict: COMPLETE

| id | scenario | status | evidence |
|----|----------|--------|----------|
| 1 | Rebuild after a change in one component, in `src/contracts` and in a test file: today, `mold`, Cranelift | covered | three rounds in turn, the table of the item |
| 2 | The `vault-core` and transfer tests with Cranelift code | covered | the same |
| 3 | Adopted or refused with numbers, written in `environment_strategy.md` | covered | both refused |
| 4 | D89: 13 tests with an everyday and a full size | covered | 12 pass in 12 s; all 13 pass at full size in 132 s |
| 5 | D89: the full sizes run every night, and a renamed test is noticed | covered, not yet seen in CI | `scripts/ci/full-size-tests.sh`, job `full-size-tests`; the script fails unless 13 tests ran |
