-- Owner: components/03_transfer. Reverts 20261223110000_add_google_drive_too_large_failure.up.sql; a run that ended
-- drive_too_large reads as listing_refused.
UPDATE google_drive_runs SET failure = 'listing_refused' WHERE failure = 'drive_too_large';
ALTER TABLE google_drive_runs DROP CONSTRAINT google_drive_runs_failure_check;
ALTER TABLE google_drive_runs ADD CONSTRAINT google_drive_runs_failure_check CHECK (
    (state = 'failed') = (failure IS NOT NULL)
    AND (failure IS NULL OR failure IN ('no_space', 'quota_exceeded', 'storage_full', 'reconnect_needed',
        'disconnected', 'target_in_vault', 'target_not_a_folder', 'tree_changed', 'account_not_active',
        'listing_refused'))
);
