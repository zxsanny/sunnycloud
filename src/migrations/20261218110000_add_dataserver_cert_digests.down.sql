-- Drops only bookkeeping: the next confirmed bundle records the certificates again.
ALTER TABLE data_servers
    DROP COLUMN confirmed_db_cert_digests,
    DROP COLUMN pending_db_cert_digests;
