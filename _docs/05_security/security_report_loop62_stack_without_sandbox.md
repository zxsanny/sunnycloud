# Security audit, loop 62: the try-out stack without its sandbox

**Date**: 2026-12-29. **Scope**: `scripts/dev/acceptance-{lib,up,status}.sh`. **Verdict**: PASS. Audited in full because the change
loosens an isolation; no product code changed.

| Check | Result |
|-------|--------|
| Who allowed it | the owner, 2026-12-25 (N29) and 2026-12-29; off unless `ACC_NO_SANDBOX=1` is set |
| The live stack | `mvp-lib.sh` and `mvp-*.sh` are unchanged; the override lives in `acceptance-lib.sh`, which they do not read |
| Reach from the network | refused with any `ACC_HOST` but `localhost`; measured: all seven listeners on 127.0.0.1 |
| Programs that open files of other people | the decoders and the Office process are not started in this mode |
| What stays on | `NoNewPrivs: 1` and a system call filter, read from `/proc/<pid>/status` of the api and the worker, also after `api-ctl start` |
| Input of the setting | only 0 and 1; anything else ends the script |
| Open `revisit-security` rows | none names this code |

| # | Severity | Finding | What was done |
|---|----------|---------|---------------|
| 1 | Low, accepted by the owner | In this mode the api and the worker have the rights of the login user (home folder, other projects, the Docker group) | stated in the runbook: own test files only |
| 2 | Low | The sign-in page of the stack is open to every user and program of the same machine while it runs, as it is with the sandbox | `acceptance-down.sh` removes the stack after the check |
