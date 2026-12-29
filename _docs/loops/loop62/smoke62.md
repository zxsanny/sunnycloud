# Loop 62 smoke: the try-out stack on rig without its sandbox

SMOKE: PASS (agent-verified)

Checked on rig, 2026-12-29, with the scripts of commit b6809fe2 and the server programs of 2026-12-25.

- [x] without the setting: ends in 0.1 s, names `226/NAMESPACE` and the setting, leaves nothing behind
- [x] `ACC_NO_SANDBOX=1`: `up at http://localhost:18800`; a second start leaves the running parts alone
- [x] `acceptance-status.sh` ends with 0 without repeating the setting; all seven listeners on 127.0.0.1
- [x] `NoNewPrivs` and the system call filter are on for the api and the worker, also after `api-ctl` stop and start
- [x] `acceptance-curl-check.sh`: all checks passed (sign-in, invite, WebSocket)
- [x] refused: together with `ACC_HOST=192.168.1.5`, and the value `yes`
- [x] `acceptance-down.sh` leaves no unit, container, data folder or listener

Not run: `shellcheck` (not installed on rig; `bash -n` passes), and the default start on a host that accepts the sandbox
(zxstation is not reachable from rig).

## For the operator

Nothing here.
