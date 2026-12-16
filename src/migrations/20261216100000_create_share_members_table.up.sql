-- Owner: components/06_sharing (domain word share). One table, node_shares (ADR-020, contract user_shares.md): the
-- user member_id may view or edit the node node_id of the account account_id. Ids and times come from the
-- application. The node is named through (node_id, account_id), so a share never points at another account's node,
-- and purging the node removes its shares (ON DELETE CASCADE; the cascade is not subject to row-level security).
-- Two accounts see a row: the owner, and the member who finds the share and may give it up. Only the owner creates
-- or changes one, so a member cannot raise the own role. No system branch: nothing reads the table across accounts.
-- Row-level security is ENABLE, no FORCE: the owner (sunnycloud_migrator) bypasses it, the API role does not.
CREATE TABLE node_shares (
    id uuid NOT NULL,
    account_id uuid NOT NULL,
    node_id uuid NOT NULL,
    member_id uuid NOT NULL,
    role text NOT NULL,
    created_at timestamptz NOT NULL,
    CONSTRAINT node_shares_pkey PRIMARY KEY (id),
    CONSTRAINT node_shares_node_id_member_id_key UNIQUE (node_id, member_id),
    CONSTRAINT node_shares_account_id_fkey FOREIGN KEY (account_id) REFERENCES accounts (id) ON DELETE RESTRICT,
    CONSTRAINT node_shares_member_id_fkey FOREIGN KEY (member_id) REFERENCES accounts (id) ON DELETE RESTRICT,
    CONSTRAINT node_shares_node_id_account_id_fkey FOREIGN KEY (node_id, account_id) REFERENCES nodes (id, account_id) ON DELETE CASCADE,
    CONSTRAINT node_shares_role_check CHECK (role IN ('viewer', 'editor')),
    CONSTRAINT node_shares_member_id_check CHECK (member_id <> account_id)
);
CREATE INDEX node_shares_account_id_idx ON node_shares (account_id);
CREATE INDEX node_shares_member_id_idx ON node_shares (member_id);

ALTER TABLE node_shares ENABLE ROW LEVEL SECURITY;

CREATE POLICY node_shares_read ON node_shares FOR SELECT USING (
    (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid) IN (account_id, member_id)
);
CREATE POLICY node_shares_end ON node_shares FOR DELETE USING (
    (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid) IN (account_id, member_id)
);
CREATE POLICY node_shares_grant ON node_shares FOR INSERT WITH CHECK (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
);
CREATE POLICY node_shares_change ON node_shares FOR UPDATE USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
);

GRANT SELECT, INSERT, UPDATE, DELETE ON node_shares TO sunnycloud;
