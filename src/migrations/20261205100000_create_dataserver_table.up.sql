-- Owner: components/21_data_server (domain word dataserver, ADR-019, additive). One row per data server on the
-- main server, from "added on the admin page" to "revoked"; an installation has zero or more. Rows are kept after
-- revocation for the audit trail, so the API role gets no DELETE. Secrets never
-- appear: the join code and the token only as SHA-256 hashes, the only key the data server's public key (X25519,
-- 32 bytes; its private half never leaves the data server, D11). The replication login's password is in the
-- sealed bundle only (D8). epoch_at_enrol binds the enrolment to the database it was made in, so a restore of an
-- older database can invalidate it (task AZ-4511 chooses the check). Ids and timestamps come from the
-- application, so no id or time column has a default. The table is installation-level: row-level security is
-- ENABLE, no FORCE, with a system-scope-only policy, so a request in an account's scope sees no row (fail
-- closed); the owner (sunnycloud_migrator) bypasses it. A token rotation sets rotation_requested_at; the next
-- authenticated contact mints the token and keeps only its hash in pending_token_hash, so no raw token is stored.
-- The replication login and slot names are built by the application and later pasted into SQL that takes no
-- parameters, so their shape is checked here. data_server_key_overrides keeps the admin's override of the key
-- rotation gate per master key id (D11).
CREATE TABLE data_servers (
    id uuid NOT NULL,
    name text NOT NULL,
    state text NOT NULL,
    added_at timestamptz NOT NULL,
    join_code_hash bytea,
    join_code_expires_at timestamptz,
    enrolled_at timestamptz,
    token_hash bytea,
    pending_token_hash bytea,
    rotation_requested_at timestamptz,
    public_key bytea,
    epoch_at_enrol bigint,
    bundle_version bigint,
    confirmed_key_ids smallint[] NOT NULL,
    replication_login text,
    replication_slot text,
    last_contact_at timestamptz,
    revoked_at timestamptz,
    CONSTRAINT data_servers_pkey PRIMARY KEY (id),
    CONSTRAINT data_servers_state_check CHECK (state IN ('waiting_for_join', 'enrolled', 'revoked')),
    CONSTRAINT data_servers_name_check CHECK (length(name) BETWEEN 1 AND 100),
    CONSTRAINT data_servers_join_code_hash_key UNIQUE (join_code_hash),
    CONSTRAINT data_servers_token_hash_key UNIQUE (token_hash),
    CONSTRAINT data_servers_pending_token_hash_key UNIQUE (pending_token_hash),
    CONSTRAINT data_servers_replication_login_key UNIQUE (replication_login),
    CONSTRAINT data_servers_replication_slot_key UNIQUE (replication_slot),
    CONSTRAINT data_servers_replication_names_check CHECK (
        (replication_login IS NULL OR replication_login ~ '^[a-z0-9_]{1,63}$')
        AND (replication_slot IS NULL OR replication_slot ~ '^[a-z0-9_]{1,63}$')
    ),
    CONSTRAINT data_servers_hash_length_check CHECK (
        (join_code_hash IS NULL OR octet_length(join_code_hash) = 32)
        AND (token_hash IS NULL OR octet_length(token_hash) = 32)
        AND (pending_token_hash IS NULL OR octet_length(pending_token_hash) = 32)
    ),
    CONSTRAINT data_servers_public_key_check CHECK (public_key IS NULL OR octet_length(public_key) = 32),
    -- Waiting: a join code and no token. Enrolled: a token and a public key, no join code. Revoked: no credential.
    CONSTRAINT data_servers_state_shape_check CHECK (
        (state = 'waiting_for_join' AND join_code_hash IS NOT NULL AND join_code_expires_at IS NOT NULL
            AND token_hash IS NULL AND pending_token_hash IS NULL AND rotation_requested_at IS NULL)
        OR (state = 'enrolled' AND join_code_hash IS NULL AND token_hash IS NOT NULL AND public_key IS NOT NULL
            AND enrolled_at IS NOT NULL)
        OR (state = 'revoked' AND join_code_hash IS NULL AND token_hash IS NULL AND pending_token_hash IS NULL
            AND rotation_requested_at IS NULL AND revoked_at IS NOT NULL)
    )
);

CREATE TABLE data_server_key_overrides (
    master_key_id smallint NOT NULL,
    overridden_at timestamptz NOT NULL,
    overridden_by uuid, -- the admin account; NULL when the operator command line overrode
    CONSTRAINT data_server_key_overrides_pkey PRIMARY KEY (master_key_id)
);

ALTER TABLE data_servers ENABLE ROW LEVEL SECURITY;
ALTER TABLE data_server_key_overrides ENABLE ROW LEVEL SECURITY;

CREATE POLICY data_servers_system ON data_servers USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

CREATE POLICY data_server_key_overrides_system ON data_server_key_overrides USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE ON data_servers, data_server_key_overrides TO sunnycloud;
