-- Owner: components/21_data_server (domain word dataserver, AZ-4740, AZ-4741). Which file has a copy on which lent
-- computer. A row is written before the first byte is handed out and stays until the computer says it erased the copy,
-- so nothing on a member's computer is ever forgotten: machine_id, blob_id and account_id therefore have no foreign
-- keys. account_id is NULL only for a copy a computer brought along that this database does not know.
-- claimed_at: the computer says it holds the whole file. proven_at: it answered a question about the whole file with the
-- answer the main server worked out itself; only this makes a copy count. gone_at: the main server no longer has the
-- file; the copy is ordered erased 30 days later. erase_ordered_at: the computer is told to erase it at every contact.
-- storage_questions holds the open questions, never an expected answer. storage_erase_stops has one row while erasing
-- after a mass deletion waits for an administrator.
ALTER TABLE storage_machines
    ADD COLUMN limit_bytes bigint,
    ADD COLUMN used_bytes bigint,
    ADD COLUMN free_bytes bigint,
    ADD CONSTRAINT storage_machines_space_check CHECK (limit_bytes >= 0 AND used_bytes >= 0 AND free_bytes >= 0);

CREATE TABLE storage_copies (
    machine_id uuid NOT NULL,
    blob_id uuid NOT NULL,
    account_id uuid,
    stored_len bigint NOT NULL,
    handed_out_at timestamptz,
    claimed_at timestamptz,
    proven_at timestamptz,
    gone_at timestamptz,
    gone_released boolean NOT NULL DEFAULT false,
    erase_ordered_at timestamptz,
    CONSTRAINT storage_copies_pkey PRIMARY KEY (machine_id, blob_id),
    CONSTRAINT storage_copies_stored_len_check CHECK (stored_len >= 0),
    CONSTRAINT storage_copies_proof_check CHECK (proven_at IS NULL OR claimed_at IS NOT NULL)
);

CREATE INDEX storage_copies_blob_idx ON storage_copies (blob_id);
CREATE INDEX storage_copies_account_idx ON storage_copies (account_id);
CREATE INDEX storage_copies_gone_idx ON storage_copies (gone_at) WHERE gone_at IS NOT NULL;
CREATE INDEX storage_copies_erase_idx ON storage_copies (machine_id) WHERE erase_ordered_at IS NOT NULL;
CREATE INDEX storage_copies_fetch_idx ON storage_copies (machine_id)
    WHERE claimed_at IS NULL AND erase_ordered_at IS NULL;

CREATE TABLE storage_questions (
    id uuid NOT NULL,
    machine_id uuid NOT NULL,
    blob_id uuid NOT NULL,
    question_key bytea NOT NULL,
    asked_at timestamptz NOT NULL,
    expires_at timestamptz NOT NULL,
    answer bytea,
    CONSTRAINT storage_questions_pkey PRIMARY KEY (id),
    CONSTRAINT storage_questions_copy_key UNIQUE (machine_id, blob_id),
    CONSTRAINT storage_questions_copy_fkey FOREIGN KEY (machine_id, blob_id)
        REFERENCES storage_copies (machine_id, blob_id) ON DELETE CASCADE,
    CONSTRAINT storage_questions_length_check CHECK (
        octet_length(question_key) = 32 AND (answer IS NULL OR octet_length(answer) = 32)
    )
);

CREATE TABLE storage_erase_stops (
    only_one boolean NOT NULL DEFAULT true,
    stopped_at timestamptz NOT NULL,
    CONSTRAINT storage_erase_stops_pkey PRIMARY KEY (only_one),
    CONSTRAINT storage_erase_stops_one_check CHECK (only_one)
);

ALTER TABLE storage_copies ENABLE ROW LEVEL SECURITY;
ALTER TABLE storage_questions ENABLE ROW LEVEL SECURITY;
ALTER TABLE storage_erase_stops ENABLE ROW LEVEL SECURITY;

CREATE POLICY storage_copies_system ON storage_copies USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

CREATE POLICY storage_questions_system ON storage_questions USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

CREATE POLICY storage_erase_stops_system ON storage_erase_stops USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE, DELETE ON storage_copies, storage_questions, storage_erase_stops TO sunnycloud;
