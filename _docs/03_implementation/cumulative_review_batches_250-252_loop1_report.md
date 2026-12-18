# Cumulative Code Review

**Batches**: 250-252 (AZ-4518 parts A-C: replication admin role, tunnel and admission rule, database TLS) | **Date**: 2026-12-18 | **Verdict**: PASS after one fix

## Findings

| # | Severity | Where | Finding | Outcome |
|---|----------|-------|---------|---------|
| 1 | High (Spec-Gap) | `src/components/21_data_server/src/delivery/` | AZ-4518 asks to record, per bundle version, which database certificates were delivered, so the old certificate is retired only after every enrolled data server confirmed a bundle carrying the new one. Batch 252 sealed the certificates but recorded nothing | Fixed: migration `20261218110000_add_dataserver_cert_digests` (the SHA-256 of each sealed certificate stored with the pending password and moved to `confirmed_db_cert_digests` when that version goes live); `MainKeyDelivery::lacking_certificate`; test `a_new_certificate_counts_as_delivered_only_once_its_bundle_is_confirmed` |

## Checked across the batches

- **One path to the database for replication**: the role (batch 250) can only replicate, `pg_hba.conf` (251) admits it only over TLS from the API's fixed address, and the database's TLS (252) is what the standby checks. Each layer refuses alone: proved on a throwaway PostgreSQL 18 with the release command.
- **Same stacks everywhere**: the history cap and `db-roles` are in the release, rig, dev, MVP and test stacks. `pg_hba.conf` and TLS are in release and rig only, the stacks a data server can join; the MVP stack runs the API on the host and is not supported for data servers (D25).
- **Revoke**: removing a login ends its live connections (250), and the tunnel ends when the database side does (251). A certificate's retirement waits on confirmed bundles, the same order D21 gives the password.
- **Not yet wired**: `MainReplication`, `database_address` and `DatabaseCertificates::in_folder` (with an API mount of `db_certs`) are set by the composition root in AZ-4521. Until then, the route answers 403 and bundles carry no certificate.

## Checks

- `cargo clippy` and `cargo test -p sunnycloud-data-server`: clean, all pass. `scripts/ci/check-migrations.sh`: OK (26 migrations applied, reverted, re-applied).
