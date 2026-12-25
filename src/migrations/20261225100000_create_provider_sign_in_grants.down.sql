-- Owner: components/01_identity. Reverts 20261225100000_create_provider_sign_in_grants.up.sql. Credentials ended by a
-- provider's refusal stay ended; their reason becomes `admin`, which the earlier schema knows.
UPDATE sessions SET revoke_reason = 'admin' WHERE revoke_reason = 'provider_refused';
UPDATE device_tokens SET revoke_reason = 'admin' WHERE revoke_reason = 'provider_refused';

ALTER TABLE sessions
    DROP CONSTRAINT sessions_revoke_reason_check,
    ADD CONSTRAINT sessions_revoke_reason_check
        CHECK (revoke_reason IN ('user', 'admin', 'refresh_reuse', 'account_deleted'));

ALTER TABLE device_tokens
    DROP CONSTRAINT device_tokens_revoke_reason_check,
    ADD CONSTRAINT device_tokens_revoke_reason_check
        CHECK (revoke_reason IN ('user', 'admin', 'refresh_reuse', 'account_deleted'));

DROP TABLE provider_sign_in_grants;
