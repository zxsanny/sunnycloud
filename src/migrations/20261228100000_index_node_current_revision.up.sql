-- Owner: components/02_tree. Deleting a revision makes PostgreSQL look for the node that points to it
-- (nodes_current_revision_id_account_id_fkey, ON DELETE SET NULL). Without an index each lookup read all of `nodes`:
-- 500 revisions took about 10 s with 200,000 files, and 14 ms with it. Folders have no revision, so they are left out.
-- Built inside the migration's transaction, which blocks writes to `nodes` for about 0.1 s for each 200,000 files.
CREATE INDEX nodes_current_revision_idx ON nodes (current_revision_id) WHERE current_revision_id IS NOT NULL;
