-- Owner: components/01_identity (domain word identity). What the server needs to ask a sign-in provider whether a
-- person's sign-in is still valid (AZ-4824): the provider's refresh token sealed by 04 under the master key, the
-- issuer and client it belongs to, and the last answer. One row per identity of a checked provider. `refused` keeps
-- no token: the person must sign in again. Row-level security as the other account-scoped identity tables.
CREATE TABLE provider_sign_in_grants (
    identity_id uuid NOT NULL,
    account_id uuid NOT NULL,
    issuer text NOT NULL,
    client_id text NOT NULL,
    state text NOT NULL,
    sealed_refresh_token bytea,
    master_key_id smallint,
    confirmed_at timestamptz,
    refused_at timestamptz,
    next_check_at timestamptz NOT NULL,
    CONSTRAINT provider_sign_in_grants_pkey PRIMARY KEY (identity_id),
    CONSTRAINT provider_sign_in_grants_identity_id_fkey FOREIGN KEY (identity_id) REFERENCES identities (id) ON DELETE RESTRICT,
    CONSTRAINT provider_sign_in_grants_account_id_fkey FOREIGN KEY (account_id) REFERENCES accounts (id) ON DELETE RESTRICT,
    CONSTRAINT provider_sign_in_grants_state_check CHECK (state IN ('active', 'refused')),
    CONSTRAINT provider_sign_in_grants_token_check CHECK (
        (state = 'active' AND sealed_refresh_token IS NOT NULL AND master_key_id IS NOT NULL AND refused_at IS NULL)
        OR (state = 'refused' AND sealed_refresh_token IS NULL AND master_key_id IS NULL AND refused_at IS NOT NULL)
    ),
    CONSTRAINT provider_sign_in_grants_sealed_refresh_token_check CHECK (octet_length(sealed_refresh_token) BETWEEN 41 AND 8192)
);
CREATE INDEX provider_sign_in_grants_account_id_idx ON provider_sign_in_grants (account_id);
CREATE INDEX provider_sign_in_grants_next_check_at_idx ON provider_sign_in_grants (next_check_at) WHERE state = 'active';

ALTER TABLE provider_sign_in_grants ENABLE ROW LEVEL SECURITY;

CREATE POLICY provider_sign_in_grants_tenant ON provider_sign_in_grants USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE, DELETE ON provider_sign_in_grants TO sunnycloud;

ALTER TABLE sessions
    DROP CONSTRAINT sessions_revoke_reason_check,
    ADD CONSTRAINT sessions_revoke_reason_check
        CHECK (revoke_reason IN ('user', 'admin', 'refresh_reuse', 'account_deleted', 'provider_refused'));

ALTER TABLE device_tokens
    DROP CONSTRAINT device_tokens_revoke_reason_check,
    ADD CONSTRAINT device_tokens_revoke_reason_check
        CHECK (revoke_reason IN ('user', 'admin', 'refresh_reuse', 'account_deleted', 'provider_refused'));
