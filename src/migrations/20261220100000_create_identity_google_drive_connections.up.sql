-- Owner: components/01_identity (domain word identity). A person's Google Drive connection (AZ-4722): the
-- Google address, the refresh token sealed by 04 under the master key (`SecretSealer`; the key id beside it), and
-- whether Google still accepts it. One row per account; a new connection replaces it. Row-level security as the
-- other account-scoped identity tables.
CREATE TABLE google_drive_connections (
    account_id uuid NOT NULL,
    google_email text NOT NULL,
    sealed_refresh_token bytea NOT NULL,
    master_key_id smallint NOT NULL,
    state text NOT NULL,
    connected_at timestamptz NOT NULL,
    CONSTRAINT google_drive_connections_pkey PRIMARY KEY (account_id),
    CONSTRAINT google_drive_connections_account_id_fkey FOREIGN KEY (account_id) REFERENCES accounts (id) ON DELETE RESTRICT,
    CONSTRAINT google_drive_connections_state_check CHECK (state IN ('connected', 'reconnect_needed')),
    CONSTRAINT google_drive_connections_google_email_check CHECK (length(google_email) BETWEEN 3 AND 320),
    CONSTRAINT google_drive_connections_sealed_refresh_token_check CHECK (octet_length(sealed_refresh_token) BETWEEN 41 AND 4096)
);

ALTER TABLE google_drive_connections ENABLE ROW LEVEL SECURITY;

CREATE POLICY google_drive_connections_tenant ON google_drive_connections USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE, DELETE ON google_drive_connections TO sunnycloud;
