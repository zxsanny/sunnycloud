-- Owner: components/03_transfer. Deleting a revision also looks for the committed session that names it
-- (upload_sessions_committed_revision_fkey, ON DELETE CASCADE). A committed row stays for upload_session_ttl, so a large
-- import leaves tens of thousands: with 20,000 of them 500 revisions took 1.1 s, and 14 ms with this index.
CREATE INDEX upload_sessions_committed_revision_idx ON upload_sessions (committed_revision_id)
    WHERE committed_revision_id IS NOT NULL;
