-- Owner: components/03_transfer (domain word transfer). The Google Drive import (AZ-4723, contract
-- google_drive_import.md). google_drive_runs holds a person's runs: the choices, the state the job and the person
-- move it through, the totals of the plan and the progress, and the job's claim (lease_until). At most one run per
-- account is planning, running or paused. google_drive_run_files is the stored plan of a run in the order the job
-- copies it: one row per file to copy (its folder id, Google's id and state of the file, the revision it replaces)
-- and one per skipped entry with its reason (the path is the names joined by `/`, a character no name of the tree
-- holds); a restarted job goes on with the first row not done. google_drive_copies
-- holds, per Google file, the file a run made and Google's state of it then, so the next run copies only what
-- changed. Ids and timestamps come from the application, so no column has a default. Row-level security as the
-- other account-scoped transfer tables; the runtime role gets DML only (ADR-014).
CREATE TABLE google_drive_runs (
    id uuid NOT NULL,
    account_id uuid NOT NULL,
    state text NOT NULL,
    planned boolean NOT NULL,
    failure text,
    folders text[] NOT NULL,
    include_shared boolean NOT NULL,
    target text NOT NULL,
    files_total bigint NOT NULL,
    bytes_total bigint NOT NULL,
    free_bytes bigint,
    files_done bigint NOT NULL,
    bytes_done bigint NOT NULL,
    already_there bigint NOT NULL,
    skipped bigint NOT NULL,
    started_at timestamptz NOT NULL,
    finished_at timestamptz,
    lease_until timestamptz,
    CONSTRAINT google_drive_runs_pkey PRIMARY KEY (id),
    CONSTRAINT google_drive_runs_account_id_fkey FOREIGN KEY (account_id) REFERENCES accounts (id) ON DELETE RESTRICT,
    CONSTRAINT google_drive_runs_state_check CHECK (
        state IN ('planning', 'running', 'paused', 'done', 'cancelled', 'failed')
    ),
    CONSTRAINT google_drive_runs_failure_check CHECK (
        (state = 'failed') = (failure IS NOT NULL)
        AND (failure IS NULL OR failure IN ('no_space', 'quota_exceeded', 'storage_full', 'reconnect_needed',
            'disconnected', 'target_in_vault', 'target_not_a_folder', 'tree_changed', 'account_not_active',
            'listing_refused'))
    ),
    CONSTRAINT google_drive_runs_target_check CHECK (octet_length(target) <= 4096),
    CONSTRAINT google_drive_runs_folders_check CHECK (cardinality(folders) <= 1000),
    CONSTRAINT google_drive_runs_counts_check CHECK (
        files_total >= 0 AND bytes_total >= 0 AND files_done >= 0 AND bytes_done >= 0
        AND already_there >= 0 AND skipped >= 0 AND (free_bytes IS NULL OR free_bytes >= 0)
    )
);
CREATE UNIQUE INDEX google_drive_runs_one_active_idx ON google_drive_runs (account_id)
    WHERE state IN ('planning', 'running', 'paused');
CREATE INDEX google_drive_runs_account_started_idx ON google_drive_runs (account_id, started_at DESC);
CREATE INDEX google_drive_runs_work_idx ON google_drive_runs (lease_until) WHERE state IN ('planning', 'running');

CREATE TABLE google_drive_run_files (
    run_id uuid NOT NULL,
    account_id uuid NOT NULL,
    ordinal integer NOT NULL,
    path text NOT NULL,
    state text NOT NULL,
    skip_reason text,
    parent_id uuid,
    drive_id text,
    export text,
    size bigint NOT NULL,
    mtime timestamptz,
    md5 text,
    drive_size bigint,
    replaces_node uuid,
    replaces_revision uuid,
    CONSTRAINT google_drive_run_files_pkey PRIMARY KEY (run_id, ordinal),
    CONSTRAINT google_drive_run_files_run_id_fkey FOREIGN KEY (run_id) REFERENCES google_drive_runs (id) ON DELETE CASCADE,
    CONSTRAINT google_drive_run_files_state_check CHECK (state IN ('pending', 'writing', 'done', 'skipped')),
    CONSTRAINT google_drive_run_files_path_check CHECK (octet_length(path) BETWEEN 1 AND 65536),
    CONSTRAINT google_drive_run_files_skip_check CHECK ((state = 'skipped') = (skip_reason IS NOT NULL)),
    CONSTRAINT google_drive_run_files_export_check CHECK (export IS NULL OR export IN ('docx', 'xlsx', 'pptx', 'png')),
    CONSTRAINT google_drive_run_files_drive_id_check CHECK (drive_id IS NULL OR octet_length(drive_id) BETWEEN 1 AND 256),
    CONSTRAINT google_drive_run_files_size_check CHECK (size >= 0 AND (drive_size IS NULL OR drive_size >= 0)),
    CONSTRAINT google_drive_run_files_replaces_check CHECK ((replaces_node IS NULL) = (replaces_revision IS NULL))
);
CREATE INDEX google_drive_run_files_open_idx ON google_drive_run_files (run_id, ordinal)
    WHERE state IN ('pending', 'writing');

CREATE TABLE google_drive_copies (
    account_id uuid NOT NULL,
    drive_id text NOT NULL,
    node_id uuid NOT NULL,
    md5 text,
    modified timestamptz NOT NULL,
    drive_size bigint,
    copied_at timestamptz NOT NULL,
    CONSTRAINT google_drive_copies_pkey PRIMARY KEY (account_id, drive_id),
    CONSTRAINT google_drive_copies_account_id_fkey FOREIGN KEY (account_id) REFERENCES accounts (id) ON DELETE RESTRICT,
    CONSTRAINT google_drive_copies_drive_id_check CHECK (octet_length(drive_id) BETWEEN 1 AND 256),
    CONSTRAINT google_drive_copies_drive_size_check CHECK (drive_size IS NULL OR drive_size >= 0)
);

ALTER TABLE google_drive_runs ENABLE ROW LEVEL SECURITY;
ALTER TABLE google_drive_run_files ENABLE ROW LEVEL SECURITY;
ALTER TABLE google_drive_copies ENABLE ROW LEVEL SECURITY;

CREATE POLICY google_drive_runs_tenant ON google_drive_runs USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);
CREATE POLICY google_drive_run_files_tenant ON google_drive_run_files USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);
CREATE POLICY google_drive_copies_tenant ON google_drive_copies USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE, DELETE ON google_drive_runs, google_drive_run_files, google_drive_copies TO sunnycloud;
