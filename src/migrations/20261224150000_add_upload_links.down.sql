-- Without its limit an upload link would read as a download link, so the upload links go first.
DELETE FROM share_links WHERE upload_limit_bytes IS NOT NULL;
ALTER TABLE share_links
    DROP CONSTRAINT share_links_received_check,
    DROP CONSTRAINT share_links_upload_limit_bytes_check,
    DROP COLUMN received_files,
    DROP COLUMN received_bytes,
    DROP COLUMN upload_limit_bytes;
