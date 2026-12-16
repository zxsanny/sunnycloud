-- A member's session keeps its row, so the reaper still releases its reservation; its own id takes the place of the
-- key, which the owner or another member may use too.
UPDATE upload_sessions SET client_key = id::text WHERE created_by IS NOT NULL;
ALTER TABLE upload_sessions
    DROP CONSTRAINT upload_sessions_sender_client_key_key,
    DROP COLUMN created_by,
    ADD CONSTRAINT upload_sessions_account_id_client_key_key UNIQUE (account_id, client_key);
DELETE FROM commit_receipts WHERE created_by IS NOT NULL;
ALTER TABLE commit_receipts
    DROP CONSTRAINT commit_receipts_sender_commit_id_key,
    DROP COLUMN created_by,
    ADD CONSTRAINT commit_receipts_pkey PRIMARY KEY (account_id, commit_id);
