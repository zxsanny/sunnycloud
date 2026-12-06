-- Drops only bookkeeping: a pending verifier is never needed again (the next seal makes a new one), and the live and
-- confirmed versions are rebuilt by the next confirmation.
ALTER TABLE data_servers DROP CONSTRAINT data_servers_pending_password_check;
ALTER TABLE data_servers
    DROP COLUMN confirmed_bundle_version,
    DROP COLUMN live_password_version,
    DROP COLUMN pending_password_version,
    DROP COLUMN pending_password_verifier;
