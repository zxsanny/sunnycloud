-- Owner: components/21_data_server (domain word dataserver, AZ-4747, AZ-4750, AZ-4751). Files that left the main server's
-- disk (blobs.moved_out_at) and exist only as copies on lent computers.
-- storage_copies.leaving: the computer is over the limit its owner set, so this copy of a moved file must go as soon as the
-- file is back; it no longer counts. proven_for: the move whose question this copy answered last, NULL for any other proof.
-- storage_returns: moved files with too few good copies, wanted back. storage_moves: files about to leave; both copies are
-- asked a new question that carries the move's id. storage_machine_hours: the hours (since the Unix epoch) in which a
-- computer was heard from, kept for 7 days.
ALTER TABLE storage_copies
    ADD COLUMN leaving boolean NOT NULL DEFAULT false,
    ADD COLUMN proven_for uuid;
ALTER TABLE storage_questions ADD COLUMN move_id uuid;

CREATE TABLE storage_returns (
    blob_id uuid NOT NULL,
    wanted_at timestamptz NOT NULL,
    CONSTRAINT storage_returns_pkey PRIMARY KEY (blob_id)
);

CREATE TABLE storage_moves (
    blob_id uuid NOT NULL,
    id uuid NOT NULL,
    stored_len bigint NOT NULL,
    expires_at timestamptz NOT NULL,
    CONSTRAINT storage_moves_pkey PRIMARY KEY (blob_id),
    CONSTRAINT storage_moves_id_key UNIQUE (id),
    CONSTRAINT storage_moves_stored_len_check CHECK (stored_len >= 0)
);

CREATE TABLE storage_machine_hours (
    machine_id uuid NOT NULL,
    hour bigint NOT NULL,
    CONSTRAINT storage_machine_hours_pkey PRIMARY KEY (machine_id, hour),
    CONSTRAINT storage_machine_hours_machine_id_fkey FOREIGN KEY (machine_id)
        REFERENCES storage_machines (id) ON DELETE CASCADE
);

ALTER TABLE storage_returns ENABLE ROW LEVEL SECURITY;
ALTER TABLE storage_moves ENABLE ROW LEVEL SECURITY;
ALTER TABLE storage_machine_hours ENABLE ROW LEVEL SECURITY;

CREATE POLICY storage_returns_system ON storage_returns USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

CREATE POLICY storage_moves_system ON storage_moves USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

CREATE POLICY storage_machine_hours_system ON storage_machine_hours USING (
    current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE, DELETE ON storage_returns, storage_moves, storage_machine_hours TO sunnycloud;
