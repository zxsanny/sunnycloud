# Security lite — loop 12 (AZ-4730, CI watchdog counts processor time)

Diff: `scripts/ci/watchdog.sh` (+ docs). Open `revisit-security` rows naming it: none.

| trigger | hit | note |
|---|---|---|
| T1 sensitive path | no | `scripts/ci/` is not `.github/workflows/**`; the workflow is unchanged |
| T2 sensitive content | no | |
| T3 size | no | 1 script, < 20 lines |
| T4 dependencies | no | `ps` (procps) is already on the runners |
| T5–T8 | no | |

Checks: no input from outside reaches the new code (it reads `ps -s <own session>`); no secret or log of one. Low: a
step that spins forever now ends at the job's `timeout-minutes` instead of 120 s (D1, accepted).

Verdict: **CLEAN**.
