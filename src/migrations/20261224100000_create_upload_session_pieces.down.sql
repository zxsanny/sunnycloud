-- The pieces go back into their rows; a missing piece (and every piece of a committed row) is one with nothing received.
UPDATE upload_sessions s SET received = whole.received, block_hashes = whole.block_hashes
FROM (
    SELECT u.id,
        string_agg(coalesce(p.received, decode(repeat('00', (n.blocks + 7) / 8), 'hex')), ''::bytea ORDER BY n.piece)
            AS received,
        string_agg(coalesce(p.block_hashes, decode(repeat('00', n.blocks * 32), 'hex')), ''::bytea ORDER BY n.piece)
            AS block_hashes
    FROM upload_sessions u
    CROSS JOIN LATERAL (
        SELECT g AS piece, least(256, u.block_count - g * 256) AS blocks
        FROM generate_series(0, (u.block_count - 1) / 256) AS g
    ) n
    LEFT JOIN upload_session_pieces p ON p.session_id = u.id AND p.piece = n.piece
    WHERE u.block_count > 1
    GROUP BY u.id
) whole
WHERE s.id = whole.id;
DROP TABLE upload_session_pieces;
ALTER TABLE upload_sessions
    DROP CONSTRAINT upload_sessions_id_account_id_key,
    DROP CONSTRAINT upload_sessions_received_check,
    ADD CONSTRAINT upload_sessions_received_check CHECK (octet_length(received) = (block_count + 7) / 8),
    DROP CONSTRAINT upload_sessions_block_hashes_check,
    ADD CONSTRAINT upload_sessions_block_hashes_check CHECK (octet_length(block_hashes) = 32 * block_count);
