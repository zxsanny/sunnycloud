-- Forward-only: this file is never edited once released; a schema change is the next numbered file.
-- entry.rel_path is the lookup form of the path (the path itself on a case-sensitive pair, its components
-- folded by name_key on a case-insensitive one); disk_path holds the path as it is on disk when that differs.
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

-- merge_owed: the pair has to be compared with the whole server folder before anything is sent or applied.
-- AUTOINCREMENT: work of a removed pair that is still ending must not find a new pair under its id.
CREATE TABLE pair (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    server_node_id BLOB NOT NULL,
    local_root TEXT NOT NULL,
    rules TEXT NOT NULL,
    root_sentinel TEXT NOT NULL,
    case_insensitive INTEGER NOT NULL,
    state TEXT NOT NULL,
    hold_detail TEXT,
    merge_owed TEXT
);

CREATE TABLE entry (
    pair_id INTEGER NOT NULL REFERENCES pair (id) ON DELETE CASCADE,
    rel_path TEXT NOT NULL,
    disk_path TEXT,
    node_id BLOB,
    revision_id BLOB,
    content_hash BLOB,
    size INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    file_id TEXT NOT NULL,
    state TEXT NOT NULL,
    settle_until INTEGER,
    escaped_from TEXT,
    staged_key BLOB,
    problem TEXT,
    PRIMARY KEY (pair_id, rel_path)
) WITHOUT ROWID;

CREATE INDEX entry_file_id ON entry (pair_id, file_id);
CREATE INDEX entry_node_id ON entry (pair_id, node_id);
CREATE INDEX entry_not_synced ON entry (pair_id, state) WHERE state <> 'synced';
-- For the lists and counters of the settings window.
CREATE INDEX entry_problem ON entry (pair_id, rel_path) WHERE problem IS NOT NULL;
CREATE INDEX entry_escaped ON entry (pair_id, rel_path) WHERE escaped_from IS NOT NULL;

-- Small-file batches staged but not yet resolved (sync-core BatchRecord); entries is the JSON list.
CREATE TABLE batch (
    commit_id TEXT PRIMARY KEY,
    pair_id INTEGER NOT NULL REFERENCES pair (id) ON DELETE CASCADE,
    entries TEXT NOT NULL
) WITHOUT ROWID;

-- Resume state of one large upload (sync-core UploadCheckpoint); rel_path is the lookup form, as in entry.
-- blocklist is the 32-byte block hashes in order and doubles as the incremental hash state.
CREATE TABLE upload_checkpoint (
    pair_id INTEGER NOT NULL REFERENCES pair (id) ON DELETE CASCADE,
    rel_path TEXT NOT NULL,
    session_id TEXT,
    commit_id TEXT NOT NULL,
    file_hash BLOB,
    state TEXT NOT NULL,
    blocklist BLOB NOT NULL,
    PRIMARY KEY (pair_id, rel_path)
) WITHOUT ROWID;

-- The newest feed row of a node that is not applied yet; item is the ChangeItem as JSON. relist: the folder was
-- deleted and came back, so its content has to be listed again. undo: the entry as it was before a download that
-- is being put in place; it is there only between the write of the entry and the end of the rename.
CREATE TABLE kept_row (
    pair_id INTEGER NOT NULL REFERENCES pair (id) ON DELETE CASCADE,
    node_id BLOB NOT NULL,
    item TEXT NOT NULL,
    relist INTEGER NOT NULL DEFAULT 0,
    undo TEXT,
    PRIMARY KEY (pair_id, node_id)
) WITHOUT ROWID;
