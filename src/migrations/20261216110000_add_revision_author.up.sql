-- Owner: components/02_tree. The member of a share who wrote the revision (ADR-020, contract user_shares.md). NULL
-- means the account itself, or a member whose account is gone. The partial index serves the foreign key's SET NULL.
ALTER TABLE revisions
    ADD COLUMN created_by uuid,
    ADD CONSTRAINT revisions_created_by_fkey FOREIGN KEY (created_by) REFERENCES accounts (id) ON DELETE SET NULL,
    ADD CONSTRAINT revisions_created_by_check CHECK (created_by <> account_id);
CREATE INDEX revisions_created_by_idx ON revisions (created_by) WHERE created_by IS NOT NULL;
