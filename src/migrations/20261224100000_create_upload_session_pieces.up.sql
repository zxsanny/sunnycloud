-- Owner: components/03_transfer (AZ-4791, decision D77). The progress of an upload of more than one block, in pieces of
-- 256 blocks: a checkpoint writes only the pieces that changed, so its cost no longer grows with the file (500 GiB has
-- 256,000 blocks, 8 MB of hashes). A piece holds the received bits of its blocks together with their hashes (layouts as
-- in upload_sessions), so whichever piece was written last, a set bit always has its hash. A missing piece is a piece
-- with nothing received.
-- upload_sessions.received and block_hashes stay the progress of a row of at most one block (every staged small file)
-- and are empty for a longer one; the two CHECKs are widened for that. Open uploads are carried over.
ALTER TABLE upload_sessions
    ADD CONSTRAINT upload_sessions_id_account_id_key UNIQUE (id, account_id),
    DROP CONSTRAINT upload_sessions_received_check,
    ADD CONSTRAINT upload_sessions_received_check CHECK (
        octet_length(received) = (block_count + 7) / 8 OR (block_count > 1 AND octet_length(received) = 0)
    ),
    DROP CONSTRAINT upload_sessions_block_hashes_check,
    ADD CONSTRAINT upload_sessions_block_hashes_check CHECK (
        octet_length(block_hashes) = 32 * block_count OR (block_count > 1 AND octet_length(block_hashes) = 0)
    );

CREATE TABLE upload_session_pieces (
    session_id uuid NOT NULL,
    piece integer NOT NULL,
    account_id uuid NOT NULL,
    received bytea NOT NULL,
    block_hashes bytea NOT NULL,
    CONSTRAINT upload_session_pieces_pkey PRIMARY KEY (session_id, piece),
    CONSTRAINT upload_session_pieces_session_fkey FOREIGN KEY (session_id, account_id)
        REFERENCES upload_sessions (id, account_id) ON DELETE CASCADE,
    CONSTRAINT upload_session_pieces_piece_check CHECK (piece >= 0),
    CONSTRAINT upload_session_pieces_block_hashes_check CHECK (
        octet_length(block_hashes) BETWEEN 32 AND 8192 AND octet_length(block_hashes) % 32 = 0
    ),
    CONSTRAINT upload_session_pieces_received_check CHECK (
        octet_length(received) = (octet_length(block_hashes) / 32 + 7) / 8
    )
);

ALTER TABLE upload_session_pieces ENABLE ROW LEVEL SECURITY;
CREATE POLICY upload_session_pieces_tenant ON upload_session_pieces USING (
    account_id = (SELECT NULLIF(current_setting('sunnycloud.account_id', true), '')::uuid)
    OR current_setting('sunnycloud.scope', true) = 'system'
);
GRANT SELECT, INSERT, UPDATE, DELETE ON upload_session_pieces TO sunnycloud;

INSERT INTO upload_session_pieces (session_id, piece, account_id, received, block_hashes)
SELECT s.id, p.piece, s.account_id,
    substring(s.received FROM p.piece * 32 + 1 FOR 32),
    substring(s.block_hashes FROM p.piece * 8192 + 1 FOR 8192)
FROM upload_sessions s CROSS JOIN LATERAL generate_series(0, (s.block_count - 1) / 256) AS p (piece)
WHERE s.block_count > 1 AND s.committed_revision_id IS NULL;
UPDATE upload_sessions SET received = ''::bytea, block_hashes = ''::bytea WHERE block_count > 1;
