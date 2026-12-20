# Decisions: CI watchdog counts processor time (loop 12)

## D1 Processor time counts as work in every watchdog step — auto-applied
Instead of a longer silent limit for one step (the 600 s overrides of `ci.yml:119-155,309`), the watchdog treats a change
in the processor time of the step's session as work, for every step, as the queue item prefers. Reversible: yes (one
script). If wrong: nothing leaks; a step that spins without progress runs until its job's `timeout-minutes` instead of
120 s (CI minutes only). Standard: the long-running-jobs rule names process CPU time as a progress signal. Undo: drop
the `cpu` comparison in `watchdog.sh`.
