-- Owner: components/04_blobstore (AZ-4746, D66). moved_out_at: the file left this server's disk on purpose; computers of two
-- people hold proven copies (storage_copies). NULL: the file belongs on this disk, so its absence is damage.
ALTER TABLE blobs
    ADD COLUMN moved_out_at timestamptz,
    ADD CONSTRAINT blobs_moved_out_check CHECK (moved_out_at IS NULL OR state <> 'uploading');

CREATE INDEX blobs_moved_out_idx ON blobs (id) WHERE moved_out_at IS NOT NULL;
