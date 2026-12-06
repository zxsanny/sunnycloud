-- Owner: components/21_data_server (domain word dataserver, ADR-019, additive). Decision D21 (2026-12-06, "Apply on
-- confirm"): each sealed key bundle carries a fresh replication password, but the login takes it only when the data
-- server confirms that bundle version, so a refused bundle or a lost reply never cuts replication. Until then the
-- main server keeps only the password's SCRAM-SHA-256 verifier (never the password) with its bundle version; a newer
-- seal overwrites it; revoke clears it. live_password_version is the version whose password the login has;
-- confirmed_bundle_version is the last version the data server confirmed (bundle_version stays "last sealed").
ALTER TABLE data_servers
    ADD COLUMN pending_password_verifier text,
    ADD COLUMN pending_password_version bigint,
    ADD COLUMN live_password_version bigint,
    ADD COLUMN confirmed_bundle_version bigint;
ALTER TABLE data_servers ADD CONSTRAINT data_servers_pending_password_check CHECK (
    (pending_password_verifier IS NULL) = (pending_password_version IS NULL)
    AND (pending_password_verifier IS NULL OR pending_password_verifier LIKE 'SCRAM-SHA-256$%')
    AND (state <> 'revoked' OR pending_password_verifier IS NULL)
);
