-- Schema version 4 (18 section 4, D40): the PhotoKit identifier of a resource, the group that links the resources of one
-- photo, and whether its original was still in iCloud at the last try. Android leaves all three empty.
ALTER TABLE asset ADD COLUMN content_identifier TEXT;
ALTER TABLE asset ADD COLUMN group_id TEXT;
ALTER TABLE asset ADD COLUMN needs_download INTEGER NOT NULL DEFAULT 0 CHECK (needs_download IN (0, 1));
