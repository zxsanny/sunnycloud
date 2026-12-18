-- Owner: components/21_data_server (domain word dataserver, ADR-019, additive). AZ-4518, decision D25: each sealed key
-- bundle carries the database's TLS certificates the standby trusts. A certificate is retired only after every
-- enrolled data server confirmed a bundle that carries its successor, so the main server records the SHA-256 of each
-- certificate it sealed with the pending password (same version, same lifetime), and copies them to
-- confirmed_db_cert_digests when that version's password goes live.
ALTER TABLE data_servers
    ADD COLUMN pending_db_cert_digests bytea[],
    ADD COLUMN confirmed_db_cert_digests bytea[] NOT NULL DEFAULT '{}';
