-- Owner: components/03_transfer. Reverts 20261220130000_google_drive_import_keep_in_sync.up.sql; a syncing run ends done.
DROP TABLE google_drive_run_folders;
ALTER TABLE google_drive_copies DROP CONSTRAINT google_drive_copies_place_check;
ALTER TABLE google_drive_copies DROP COLUMN drive_name, DROP COLUMN drive_parent;
ALTER TABLE google_drive_run_files DROP CONSTRAINT google_drive_run_files_place_check;
ALTER TABLE google_drive_run_files DROP COLUMN drive_name, DROP COLUMN drive_parent;
UPDATE google_drive_runs SET state = 'done', finished_at = COALESCE(finished_at, started_at) WHERE state = 'syncing';
DROP INDEX google_drive_runs_sync_idx;
DROP INDEX google_drive_runs_one_active_idx;
CREATE UNIQUE INDEX google_drive_runs_one_active_idx ON google_drive_runs (account_id)
    WHERE state IN ('planning', 'running', 'paused');
ALTER TABLE google_drive_runs DROP CONSTRAINT google_drive_runs_sync_due_check;
ALTER TABLE google_drive_runs DROP CONSTRAINT google_drive_runs_change_token_check;
ALTER TABLE google_drive_runs DROP CONSTRAINT google_drive_runs_state_check;
ALTER TABLE google_drive_runs ADD CONSTRAINT google_drive_runs_state_check CHECK (
    state IN ('planning', 'running', 'paused', 'done', 'cancelled', 'failed')
);
ALTER TABLE google_drive_runs DROP COLUMN sync_due_at, DROP COLUMN change_token, DROP COLUMN keep_in_sync;
