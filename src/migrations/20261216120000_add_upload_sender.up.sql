-- Owner: components/03_transfer. Sharing with users (ADR-020): who sends an upload or a batch commit into the
-- account's tree. NULL is the account itself, which every row written before this migration is; else it is a member
-- of a share. The client's key and the commit id are unique per sender, so two people never meet in one session or
-- one receipt. The keys keep (account_id, client_key) and (account_id, commit_id) in front, for the same lookups.
-- No foreign key: a row lives for one upload_session_ttl or commit_receipt_ttl. When the member's account is deleted
-- before that, SET NULL would hand the session to the owner and CASCADE would drop a reservation without releasing it.
ALTER TABLE upload_sessions
    ADD COLUMN created_by uuid,
    ADD CONSTRAINT upload_sessions_created_by_check CHECK (created_by <> account_id),
    DROP CONSTRAINT upload_sessions_account_id_client_key_key,
    ADD CONSTRAINT upload_sessions_sender_client_key_key
        UNIQUE NULLS NOT DISTINCT (account_id, client_key, created_by);
ALTER TABLE commit_receipts
    ADD COLUMN created_by uuid,
    ADD CONSTRAINT commit_receipts_created_by_check CHECK (created_by <> account_id),
    DROP CONSTRAINT commit_receipts_pkey,
    ADD CONSTRAINT commit_receipts_sender_commit_id_key
        UNIQUE NULLS NOT DISTINCT (account_id, commit_id, created_by);
