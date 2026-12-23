-- Owner: components/21_data_server (domain word dataserver, AZ-4739). Computers of family members that lend disk space.
-- They hold encrypted copies only: no key, no database, no replication login, so they are not data_servers rows.
-- account_id is the lending person, without a foreign key: the row outlives the account, because its computer must
-- still be told to erase what it holds. The join code and the token are stored as SHA-256 hashes only. A removed row
-- keeps its token hash for the same reason: that token opens nothing but the order to erase everything.
-- storage_lending_permissions says who may add such a computer: everyone invited, nobody who signed up without an
-- invite until an administrator allows it; no row means no.
-- Row-level security is ENABLE, no FORCE: storage_machines admits system scope only, a permission also its own account.
CREATE TABLE storage_machines (
    id uuid NOT NULL,
    account_id uuid NOT NULL,
    name text NOT NULL,
    state text NOT NULL,
    added_at timestamptz NOT NULL,
    join_code_hash bytea,
    join_code_expires_at timestamptz,
    token_hash bytea,
    joined_at timestamptz,
    epoch_at_join bigint,
    last_contact_at timestamptz,
    removed_at timestamptz,
    CONSTRAINT storage_machines_pkey PRIMARY KEY (id),
    CONSTRAINT storage_machines_name_check CHECK (length(name) BETWEEN 1 AND 100),
    CONSTRAINT storage_machines_join_code_hash_key UNIQUE (join_code_hash),
    CONSTRAINT storage_machines_token_hash_key UNIQUE (token_hash),
    CONSTRAINT storage_machines_hash_length_check CHECK (
        (join_code_hash IS NULL OR octet_length(join_code_hash) = 32)
        AND (token_hash IS NULL OR octet_length(token_hash) = 32)
    ),
    -- Waiting: a join code and no token. Joined: a token. Removed: only a computer that had joined, its token kept.
    CONSTRAINT storage_machines_state_shape_check CHECK (
        (state = 'waiting_for_join' AND join_code_hash IS NOT NULL AND join_code_expires_at IS NOT NULL
            AND token_hash IS NULL)
        OR (state IN ('joined', 'removed') AND join_code_hash IS NULL AND token_hash IS NOT NULL
            AND joined_at IS NOT NULL AND epoch_at_join IS NOT NULL AND (state = 'removed') = (removed_at IS NOT NULL))
    )
);

CREATE INDEX storage_machines_account_idx ON storage_machines (account_id);

CREATE TABLE storage_lending_permissions (
    account_id uuid NOT NULL,
    may_lend boolean NOT NULL,
    CONSTRAINT storage_lending_permissions_pkey PRIMARY KEY (account_id),
    CONSTRAINT storage_lending_permissions_account_id_fkey FOREIGN KEY (account_id)
        REFERENCES accounts (id) ON DELETE CASCADE
);

-- Accounts that exist already: whoever came with an invite or the setup token may lend.
INSERT INTO storage_lending_permissions (account_id, may_lend)
SELECT a.id, EXISTS (SELECT 1 FROM invites i WHERE i.redeemed_by = a.id)
FROM accounts a
WHERE a.kind = 'person';

ALTER TABLE storage_machines ENABLE ROW LEVEL SECURITY;
ALTER TABLE storage_lending_permissions ENABLE ROW LEVEL SECURITY;

CREATE POLICY storage_machines_system ON storage_machines USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

-- An account is also set up in its own scope, as quota rows are.
CREATE POLICY storage_lending_permissions_tenant ON storage_lending_permissions USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE, DELETE ON storage_machines, storage_lending_permissions TO sunnycloud;
