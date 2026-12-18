# Batch Report

**Batch**: 252
**Tasks**: AZ-4518_database_replication_and_lag_alarm (part C of the rebuild: TLS on the database, and the certificate in the key bundle)
**Date**: 2026-12-18
**Tracker**: stays In Progress (part D remains)
**Last cumulative review**: batches 240-242 (the review of 250-252 follows this batch)

Decision D25 (`_docs/02_task_plans/multi-machine-storage/decisions.md`) now settles its open point. libpq cannot pin a
certificate fingerprint, so the sealed bundle carries the database's certificates themselves. The standby trusts exactly
those (`sslrootcert`, `sslmode=verify-ca`).

## What this batch builds

| Part | Files | What it does |
|------|-------|--------------|
| Database TLS | `deploy/compose.yml` (one-shot `db-tls`, volumes `db_tls_key` and `db_certs`, `ssl=on` with cert and key files on `db`); `deploy/rig/rig-deploy.sh` | Makes an EC P-256 key and a self-signed ten-year certificate once (key uid 999, 0600, db only). Never re-keys silently: a key without its certificate stops the deploy with a message |
| Bundle format 2 | `src/components/21_data_server/src/extra.rs` | The extra bytes carry a list of PEM certificates (u8 count, two while a renewal is under way) in place of the fingerprint; format 1 still reads, as a bundle without certificates |
| Certificate source | `src/components/21_data_server/src/db_certificates.rs` (`DatabaseCertificates`), `delivery/mod.rs` | Every `*.crt` in the certificate folder, in name order, read at each seal (a renewed certificate reaches the next bundle without an API restart); an unreadable folder fails the seal |
| Data server side | `receiver/state.rs`, `receiver/mod.rs` | Keeps `db_certificates.pem` (0600; every certificate ending in a newline, so a file without one does not break the PEM) and removes the old `db_cert_fingerprint` file |
| Docs | `contracts/21_data_server/ports.md`, `decisions.md` D25, `rig_runbook.md` | Format 2, constructor, file names; the rig rollout note names `db-tls` |

## Task Results

| Task | Status | Tests | Issues |
|------|--------|-------|--------|
| AZ-4518 | Part C done. D: the data server side (tunnel client, standby with fast checkpoint, rebuild past the cap, lag alarm) | `extra` unit tests (round trip with 0, 1 and 2 certificates, format 1 read, refusals); the seal test now seals two certificates from a folder that also holds a non-certificate file and checks the data server's `db_certificates.pem` and its mode | The API container does not mount `db_certs` yet: the composition root wires `DatabaseCertificates::in_folder` in AZ-4521 |

## Proofs on a throwaway PostgreSQL 18 (same image)

- `db-tls` run twice: same certificate, key `-rw------- 999 999`; with the certificate removed and the key kept, it exits 1 with its message.
- `db` started with the release command (`ssl=on`, `hba_file`): a `ds_repl_` login from 172.29.0.2 with `sslmode=verify-ca sslrootcert=current.crt` ran `IDENTIFY_SYSTEM`.

## Checks

- `scripts/ci/rust-lint.sh`: OK (9/9 steps); clippy and `cargo fmt --check` clean again after the review fixes.
- `cargo test -p sunnycloud-data-server`: all binaries pass.
- Release and rig compose configs validate; `db` depends on `db-tls` completing.

## Review

`reviews/batch_252_loop1_review.md`: two findings (minor), both fixed.
