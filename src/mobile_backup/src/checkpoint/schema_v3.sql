-- Schema version 3 (17 §4, AC-46): what the server held when this install began, and the original of an edited photo.

-- The files of the device's camera folder at the first run. A linked one is removed; `content_hash` is NULL once the
-- file is known to be gone, and its name stays taken.
CREATE TABLE server_file (
    node_id BLOB PRIMARY KEY CHECK (length(node_id) = 16),
    revision_id BLOB CHECK (revision_id IS NULL OR length(revision_id) = 16),
    name TEXT NOT NULL,
    content_hash BLOB CHECK (content_hash IS NULL OR length(content_hash) = 32)
) WITHOUT ROWID;

CREATE INDEX server_file_content_hash ON server_file (content_hash);
CREATE INDEX server_file_name_lower ON server_file (lower(name));

-- The first revision of the asset that was uploaded, kept over every later edit. It replaces `linked_from`, which no
-- build has written.
ALTER TABLE asset ADD COLUMN original_id BLOB CHECK (original_id IS NULL OR length(original_id) = 16);
ALTER TABLE asset DROP COLUMN linked_from;
