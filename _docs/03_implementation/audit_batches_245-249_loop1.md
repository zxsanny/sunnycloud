# Audit of batches 245-249 (AZ-4517 to AZ-4521, E-33 second data server)

**Date**: 2026-12-18
**Why**: the five batches were committed and pushed between 09:41 and 10:19 UTC by a session that did not hold the
autodev lock. They have no batch reports, no reviews and no CI-parity run, and their specs were never archived. The
tickets went to In Testing. CI on `dev` is red.
**Verdict**: none of the five tasks is done. The tickets go back to In Progress. The owner chose to revert the five commits (2026-12-18) and rebuild; the specs are back in `todo/`.

## CI on dev

- `rust-lint`: 7 clippy errors (`21_data_server/src/status.rs` collapsible ifs, fixed in the working tree;
  `11_http_api/src/registry/data_server/tunnel.rs` discarded results).
- Every database test (`rust-test 1-6`, `http-api-suite`, `cli-suite`, `web`): migration `20261218100000` fails with
  `SQLSTATE 42501: permission denied to create role`. The migrator has NOCREATEROLE, and the `ALTER FUNCTION ... OWNER
  TO sunnycloud_replication_admin` lines would fail next, because the migrator is not a member of that role.
- `supply-chain` (red since the N8 commit `2b612217`, 09:31): gitleaks `generic-api-key` on `_docs/OPERATOR_TODO.md`
  line 14. The two flagged words are account and container names already used elsewhere in the repository, not
  secrets. An exemption by fingerprint in `.gitleaksignore` needs the owner's yes (gotcha
  `secret-scan-reads-every-pushed-branch`).

## AZ-4517 install (`deploy/data-server/`)

Built: the two questions (folder, space), join code stored 0600 in a 0700 folder, the places for key pair, token,
keys and secrets, rootless engine with lingering, re-enrolment that keeps the answers.

Missing or wrong:
- AC-1: "not writable" is tested as root, not as `sc-data`; "disk not mounted" only warns (`findmnt --target` always
  finds `/`); "same disk as keys" runs `df` on a folder that does not exist yet, so a fresh install exits silently.
- The release has no data server role (see AZ-4521): the image runs `serve`, so the compose file would start a second
  main server. Join code removal, the AC-3 key check and the AC-6 address setting cannot work yet.
- The api runs as uid 10001; under the rootless engine files owned by `sc-data` 0600 are unreadable to it, and the
  credentials folder is mounted read-only, so it cannot write its token or key pair.
- AC-4: the rootless `dockerd` keeps its data-root on the file disk with no mount guard.
- AC-5 `check.sh`: `set -e` stops at the first missing item, so the list is never printed; key pair, token, master
  key, key check file and secrets are optional; no token, bundle-version or release-match check.
- `compose.data-server.yml`: the database password file stays empty, so `initdb` refuses and `db` never turns
  healthy; `volumes-init` cannot chown under `cap_drop: ALL` and hides it with `2>/dev/null || true`.
- No uninstall, no install documentation with the D10 owner and root steps.
- `2>/dev/null` hides real errors in `install.sh` and `check.sh`; the join code is read with visible echo.

## AZ-4518 replication and lag

Built: enrolled-token check on the tunnel route, the four SQL functions, the role in `10-roles.sh`, the API start
check against CREATEROLE and REPLICATION, `ReplicaLag::behind()` answering true while unknown, part of the lag tests.

Missing or wrong:
- The migration fails (see CI). Role and functions must come from the superuser role step (`10-roles.sh` and the
  one-shot step before `migrate` on existing volumes), as the spec says; the one-shot step does not exist.
- `ds_repl_sweep` cannot read `data_servers` (no grant) and keeps revoked servers' logins (filters only on
  `replication_login IS NOT NULL`); it is called nowhere.
- `ds_repl_remove`: the slot drop races the walsender's exit, and `pg_terminate_backend` may be refused on PG 16+.
- Helpers `ds_repl_login_name`/`ds_repl_slot_name` are owned by the migrator and called unqualified from SECURITY
  DEFINER bodies; `search_path` lacks a trailing `pg_temp`.
- The data server's end: no local listener, no WebSocket client, no standby, no base copy with fast checkpoint, no
  rebuild past the cap (`rebuild_decision` is a bare boolean, not tested against a fake port).
- No pg_hba rule, no PostgreSQL TLS, no fingerprint pinning; bundle extra format 2 and the fingerprint provider are
  not built; `MainKeyDelivery` gets `None`.
- The tunnel has no revoke watch (5 s), no keepalive, and swallows errors without a log.
- Lag is not measured from log positions; `unreachable()` before any contact never alarms (against AC-2); a race in
  `LagEvaluator` can tear its state; the lag threshold (60 s) differs from `AlarmThresholds.database_behind` (300 s).

## AZ-4519 dated copies

Built: the expiry rule and the retention check, with tests.

Missing: taking a copy (no `pg_dump` call, despite the commit message), the failure alarm and its test (AC-4), the
freeze wired to the mass-delete stop, files 0600, the removal delay read from `RemovalSettings` (hard-coded 30 days),
the "Backup and restore" documentation. Bugs: `unwrap()` in production code, unreadable entries dropped silently, a
failed delete ends the pass, a clock moving back stops new copies.

## AZ-4520 status and alarms

Built: the pure evaluator, the check-in sender's not-configured path.

Missing: the snapshot source, the `DataServerRun` implementation, the Health tab contributor, the route, the operator
commands, admin-only access (AC-7), alarm start time and advised action (AC-3), release mismatch, the per-file
waiting alarm (`copy_behind` is never read), counts in the check-in message (AC-8), a producer of `StatusUnknown`
(AC-9), the once-a-minute timer and a real HTTP sender. A failed check-in is swallowed without a log. `status.rs` is
580 lines. The commit's "each alarm on/off" tests cover "off" for one alarm only.

## AZ-4521 pipeline

Built: the main server always wires `DataServerServices` into the HTTP API (enrolment, authentication, key delivery,
copy source, repair intake, replication), with URL parser tests.

Missing: the whole data server role (run mode, run loop, first-start enrolment, bundle fetch and confirm, token
rotation, the link, tunnel client, copy, removal, repair, self-check, stale-stage sweep, dated copies, check-in), the
rotation-gate check at start and its override command, status on the Health tab, the operator commands, the typed
settings, the AC-2/AC-3 composition tests, the component pipeline test and the documentation. The repair staging
root sits inside the blob volume, which the task notes forbid.

## Discovered during implementation

| Spec ref | Finding | Proposed handling | Clarity |
|----------|---------|-------------------|---------|
| AZ-4518 / AZ-4520 | Two lag thresholds for one alarm (60 s and 300 s) | One threshold in typed settings, read by both | clear |
| AZ-4517 | The image has no data server role; the installer depends on AZ-4521 | Build the role first, then finish the installer | clear |
