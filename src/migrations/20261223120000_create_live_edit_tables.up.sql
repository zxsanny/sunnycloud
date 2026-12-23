-- Owner: components/22_live_edit (domain word live_edit). The journal of files open for live editing (ADR-025): what
-- was confirmed to a browser and is not in a revision yet. Content is sealed by 04 under the master key
-- (`SecretSealer`; the key id beside it). Both tables go with the file when 02 purges it.
CREATE TABLE live_edit_rooms (
    node_id uuid NOT NULL,
    account_id uuid NOT NULL,
    room_id uuid NOT NULL,
    base_revision_id uuid NOT NULL,
    -- Byte order mark and CRLF of the file, as 22 packs them.
    form smallint NOT NULL,
    sealed_state bytea NOT NULL,
    master_key_id smallint NOT NULL,
    -- Who edited last, while something is not saved. No foreign keys: the save falls back to the owner.
    unsaved_by uuid,
    unsaved_label text,
    unsaved_share uuid,
    CONSTRAINT live_edit_rooms_pkey PRIMARY KEY (node_id),
    CONSTRAINT live_edit_rooms_node_id_account_id_key UNIQUE (node_id, account_id),
    CONSTRAINT live_edit_rooms_node_id_account_id_fkey FOREIGN KEY (node_id, account_id)
        REFERENCES nodes (id, account_id) ON DELETE CASCADE,
    CONSTRAINT live_edit_rooms_unsaved_check CHECK (
        (unsaved_by IS NULL) = (unsaved_label IS NULL) AND (unsaved_by IS NOT NULL OR unsaved_share IS NULL)
    )
);

CREATE TABLE live_edit_updates (
    node_id uuid NOT NULL,
    account_id uuid NOT NULL,
    ordinal bigint NOT NULL,
    sealed_update bytea NOT NULL,
    master_key_id smallint NOT NULL,
    CONSTRAINT live_edit_updates_pkey PRIMARY KEY (node_id, ordinal),
    CONSTRAINT live_edit_updates_node_id_account_id_fkey FOREIGN KEY (node_id, account_id)
        REFERENCES live_edit_rooms (node_id, account_id) ON DELETE CASCADE
);

ALTER TABLE live_edit_rooms ENABLE ROW LEVEL SECURITY;
ALTER TABLE live_edit_updates ENABLE ROW LEVEL SECURITY;

CREATE POLICY live_edit_rooms_tenant ON live_edit_rooms USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);
CREATE POLICY live_edit_updates_tenant ON live_edit_updates USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);

GRANT SELECT, INSERT, UPDATE, DELETE ON live_edit_rooms, live_edit_updates TO sunnycloud;
