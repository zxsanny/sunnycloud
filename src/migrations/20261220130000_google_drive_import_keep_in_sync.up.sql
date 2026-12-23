-- Owner: components/03_transfer (domain word transfer). Keep a Google Drive import in sync (AZ-4724, contract
-- google_drive_import.md rules 8 and 9). A run keeps "Keep in sync" (keep_in_sync), Drive's change token
-- (change_token, taken when planning starts) and when it next reads the change list (sync_due_at); a syncing run
-- is active, so it counts in the one-active index. A planned file and a copy also keep the file's Drive parent and
-- name, so a move is followed only when Drive moved the file. google_drive_run_folders is a run's folder map:
-- the Drive folder, its Drive parent (none for a chosen root or the Drive's root) and name, and the folder here (none
-- for a folder the plan skipped).
ALTER TABLE google_drive_runs
    ADD COLUMN keep_in_sync boolean NOT NULL DEFAULT true,
    ADD COLUMN change_token text,
    ADD COLUMN sync_due_at timestamptz;
ALTER TABLE google_drive_runs ALTER COLUMN keep_in_sync DROP DEFAULT;
ALTER TABLE google_drive_runs DROP CONSTRAINT google_drive_runs_state_check;
ALTER TABLE google_drive_runs ADD CONSTRAINT google_drive_runs_state_check CHECK (
    state IN ('planning', 'running', 'paused', 'syncing', 'done', 'cancelled', 'failed')
);
ALTER TABLE google_drive_runs ADD CONSTRAINT google_drive_runs_change_token_check CHECK (
    change_token IS NULL OR octet_length(change_token) BETWEEN 1 AND 1024
);
ALTER TABLE google_drive_runs ADD CONSTRAINT google_drive_runs_sync_due_check CHECK (
    state <> 'syncing' OR (sync_due_at IS NOT NULL AND change_token IS NOT NULL)
);
DROP INDEX google_drive_runs_one_active_idx;
CREATE UNIQUE INDEX google_drive_runs_one_active_idx ON google_drive_runs (account_id)
    WHERE state IN ('planning', 'running', 'paused', 'syncing');
CREATE INDEX google_drive_runs_sync_idx ON google_drive_runs (sync_due_at) WHERE state = 'syncing';

ALTER TABLE google_drive_run_files
    ADD COLUMN drive_parent text,
    ADD COLUMN drive_name text;
ALTER TABLE google_drive_run_files ADD CONSTRAINT google_drive_run_files_place_check CHECK (
    (drive_parent IS NULL OR octet_length(drive_parent) BETWEEN 1 AND 256)
    AND (drive_name IS NULL OR octet_length(drive_name) BETWEEN 1 AND 4096)
);

ALTER TABLE google_drive_copies
    ADD COLUMN drive_parent text,
    ADD COLUMN drive_name text;
ALTER TABLE google_drive_copies ADD CONSTRAINT google_drive_copies_place_check CHECK (
    (drive_parent IS NULL OR octet_length(drive_parent) BETWEEN 1 AND 256)
    AND (drive_name IS NULL OR octet_length(drive_name) BETWEEN 1 AND 4096)
);

CREATE TABLE google_drive_run_folders (
    run_id uuid NOT NULL,
    account_id uuid NOT NULL,
    drive_id text NOT NULL,
    drive_parent text,
    drive_name text NOT NULL,
    node_id uuid,
    CONSTRAINT google_drive_run_folders_pkey PRIMARY KEY (run_id, drive_id),
    CONSTRAINT google_drive_run_folders_run_id_fkey FOREIGN KEY (run_id) REFERENCES google_drive_runs (id) ON DELETE CASCADE,
    CONSTRAINT google_drive_run_folders_place_check CHECK (
        octet_length(drive_id) BETWEEN 1 AND 256
        AND (drive_parent IS NULL OR octet_length(drive_parent) BETWEEN 1 AND 256)
        AND octet_length(drive_name) BETWEEN 0 AND 4096
    )
);

ALTER TABLE google_drive_run_folders ENABLE ROW LEVEL SECURITY;
CREATE POLICY google_drive_run_folders_tenant ON google_drive_run_folders USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);
GRANT SELECT, INSERT, UPDATE, DELETE ON google_drive_run_folders TO sunnycloud;
