-- Owner: components/03_transfer (domain word transfer). The progress of a Google Drive import (AZ-4725, contract
-- google_drive_import.md rule 11) names the first skipped files of a run about once a second while it copies; a
-- partial index on the skipped rows keeps that read to those rows, however large the plan.
CREATE INDEX google_drive_run_files_skipped_idx ON google_drive_run_files (run_id, ordinal)
    WHERE state = 'skipped';
