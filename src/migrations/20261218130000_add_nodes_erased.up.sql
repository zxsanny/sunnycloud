-- Owner: components/02_tree. User trash (ADR-008, AZ-4699): a deleted node the user removed for good. It leaves the
-- trash and its blobs are due at once; the row itself still waits for tombstone_horizon like any tombstone, so the feed
-- purge horizon is unchanged. A constant default adds the column without rewriting the table.
ALTER TABLE nodes ADD COLUMN erased boolean NOT NULL DEFAULT false;
