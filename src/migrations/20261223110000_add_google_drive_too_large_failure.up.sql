-- Owner: components/03_transfer (domain word transfer). A run ends 'drive_too_large' when the person's Drive has more
-- items than one listing takes (AZ-4756, contract google_drive_import.md rule 13).
ALTER TABLE google_drive_runs DROP CONSTRAINT google_drive_runs_failure_check;
ALTER TABLE google_drive_runs ADD CONSTRAINT google_drive_runs_failure_check CHECK (
    (state = 'failed') = (failure IS NOT NULL)
    AND (failure IS NULL OR failure IN ('no_space', 'quota_exceeded', 'storage_full', 'reconnect_needed',
        'disconnected', 'target_in_vault', 'target_not_a_folder', 'tree_changed', 'account_not_active',
        'listing_refused', 'drive_too_large'))
);
