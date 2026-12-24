//! The `upload_session_pieces` statements: the progress of an upload of more than one block, in pieces of
//! [`PIECE_BLOCKS`] blocks (AZ-4791, D77). A checkpoint writes the changed pieces only, so its cost does not grow with
//! the file. Each piece carries the received bits of its blocks with their hashes: when an evicted entry and its
//! successor both write a piece, the later write may forget blocks (they are asked for again), but a set bit never
//! lacks its hash. A missing piece is a piece with nothing received.

use sc_db::{DbError, DbTx};
use sqlx::Row;
use uuid::Uuid;

use crate::blocks::{HASH_LEN, PIECE_BLOCKS, as_u32, bitmap_len};
use crate::progress::Piece;

const SAVE: &str = "INSERT INTO upload_session_pieces (session_id, account_id, piece, received, block_hashes) \
     SELECT $1, $2, * FROM unnest($3::integer[], $4::bytea[], $5::bytea[]) \
     ON CONFLICT (session_id, piece) DO UPDATE SET received = excluded.received, block_hashes = excluded.block_hashes";

const RECEIVED: &str = "SELECT piece, received FROM upload_session_pieces \
     WHERE session_id = $1 AND account_id = $2";

const WHOLE: &str = "SELECT piece, received, block_hashes FROM upload_session_pieces \
     WHERE session_id = $1 AND account_id = $2";

/// Writes the pieces of a session; the caller has locked its row in the same transaction.
pub(crate) async fn save(
    tx: &mut DbTx,
    account: Uuid,
    session: Uuid,
    pieces: &[Piece],
) -> Result<(), DbError> {
    let indexes: Vec<i32> = pieces.iter().map(|piece| piece.index).collect();
    let received: Vec<&[u8]> = pieces.iter().map(|piece| &piece.received[..]).collect();
    let hashes: Vec<&[u8]> = pieces.iter().map(|piece| &piece.block_hashes[..]).collect();
    sqlx::query(SAVE)
        .bind(session)
        .bind(account)
        .bind(indexes)
        .bind(received)
        .bind(hashes)
        .execute(tx.conn())
        .await?;
    Ok(())
}

/// The `received` bitmap of the whole session.
pub(crate) async fn received(
    tx: &mut DbTx,
    account: Uuid,
    session: Uuid,
    block_count: i32,
) -> Result<Vec<u8>, DbError> {
    let mut received = vec![0u8; bitmap_len(as_u32(block_count))];
    let rows = sqlx::query(RECEIVED)
        .bind(session)
        .bind(account)
        .fetch_all(tx.conn())
        .await?;
    for row in rows {
        place(
            &mut received,
            row.try_get(0)?,
            PIECE_BLOCKS / 8,
            row.try_get(1)?,
        )?;
    }
    Ok(received)
}

/// The `received` bitmap and the block hashes of the whole session.
pub(crate) async fn whole(
    tx: &mut DbTx,
    account: Uuid,
    session: Uuid,
    block_count: i32,
) -> Result<(Vec<u8>, Vec<u8>), DbError> {
    let blocks = as_u32(block_count);
    let mut received = vec![0u8; bitmap_len(blocks)];
    let mut hashes = vec![0u8; blocks as usize * HASH_LEN];
    let rows = sqlx::query(WHOLE)
        .bind(session)
        .bind(account)
        .fetch_all(tx.conn())
        .await?;
    for row in rows {
        let piece = row.try_get(0)?;
        place(&mut received, piece, PIECE_BLOCKS / 8, row.try_get(1)?)?;
        place(&mut hashes, piece, PIECE_BLOCKS * HASH_LEN, row.try_get(2)?)?;
    }
    Ok((received, hashes))
}

/// Copies piece `index` into the whole; a piece must fill exactly its part.
fn place(whole: &mut [u8], index: i32, piece_len: usize, piece: &[u8]) -> Result<(), DbError> {
    let part = usize::try_from(index)
        .ok()
        .and_then(|index| whole.chunks_mut(piece_len).nth(index))
        .filter(|part| part.len() == piece.len())
        .ok_or_else(|| DbError::Other(format!("upload piece {index} does not fit its session")))?;
    part.copy_from_slice(piece);
    Ok(())
}
