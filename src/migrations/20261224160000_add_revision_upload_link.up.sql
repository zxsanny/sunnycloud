-- Owner: components/02_tree. The upload link through which the revision was received (ADR-027). No foreign key: the id
-- outlives its link, so a received file never turns into one of the owner's own.
ALTER TABLE revisions
    ADD COLUMN upload_link_id uuid,
    ADD CONSTRAINT revisions_upload_link_id_check CHECK (upload_link_id IS NULL OR created_by IS NULL);
