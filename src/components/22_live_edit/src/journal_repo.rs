//! Statements on `live_edit_rooms` and `live_edit_updates`. One room task writes the rows of its file, so an ordinal is
//! simply the next one.

use contracts::SealedSecret;
use sc_db::{Db, DbError, DbTx, RunError};
use sqlx::Row;
use uuid::Uuid;

const OPEN_FILES: &str = "SELECT account_id, node_id FROM live_edit_rooms ORDER BY node_id";

const FIND: &str = "SELECT room_id, base_revision_id, form, sealed_state, master_key_id, unsaved_by, \
    unsaved_label, unsaved_share FROM live_edit_rooms WHERE account_id = $1 AND node_id = $2";

const UPDATES: &str = "SELECT sealed_update, master_key_id FROM live_edit_updates \
    WHERE account_id = $1 AND node_id = $2 ORDER BY ordinal";

const DELETE_UPDATES: &str = "DELETE FROM live_edit_updates WHERE account_id = $1 AND node_id = $2";

const PUT: &str = "INSERT INTO live_edit_rooms (account_id, node_id, room_id, base_revision_id, form, \
    sealed_state, master_key_id, unsaved_by, unsaved_label, unsaved_share) \
    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
    ON CONFLICT (node_id) DO UPDATE SET room_id = EXCLUDED.room_id, \
    base_revision_id = EXCLUDED.base_revision_id, form = EXCLUDED.form, sealed_state = EXCLUDED.sealed_state, \
    master_key_id = EXCLUDED.master_key_id, unsaved_by = EXCLUDED.unsaved_by, \
    unsaved_label = EXCLUDED.unsaved_label, unsaved_share = EXCLUDED.unsaved_share";

const TOUCH: &str = "UPDATE live_edit_rooms SET unsaved_by = $3, unsaved_label = $4, unsaved_share = $5 \
    WHERE account_id = $1 AND node_id = $2";

const APPEND: &str = "INSERT INTO live_edit_updates (account_id, node_id, ordinal, sealed_update, master_key_id) \
    SELECT $1, $2, u.place + COALESCE((SELECT max(ordinal) FROM live_edit_updates WHERE node_id = $2), 0), \
    u.sealed, u.key FROM UNNEST($3::bytea[], $4::smallint[]) WITH ORDINALITY AS u(sealed, key, place)";

const DELETE: &str = "DELETE FROM live_edit_rooms WHERE account_id = $1 AND node_id = $2";

/// The person whose edit is not saved: account, label, share.
pub(crate) type Editor = (Uuid, String, Option<Uuid>);

pub(crate) struct RoomRow {
    pub room_id: Uuid,
    pub base: Uuid,
    pub form: i16,
    pub state: SealedSecret,
    pub unsaved_by: Option<Editor>,
}

/// Every file with a journal, for the start of the server: `(owner, node)`. System scope, because the owners are what it
/// asks for.
pub(crate) async fn open_files(db: &Db) -> Result<Vec<(Uuid, Uuid)>, RunError<DbError>> {
    db.run_system("live_edit_recovery", async |tx| {
        Ok(sqlx::query_as(OPEN_FILES).fetch_all(tx.conn()).await?)
    })
    .await
}

pub(crate) async fn find(
    tx: &mut DbTx,
    owner: Uuid,
    node: Uuid,
) -> Result<Option<(RoomRow, Vec<SealedSecret>)>, DbError> {
    let row = sqlx::query(FIND)
        .bind(owner)
        .bind(node)
        .fetch_optional(tx.conn())
        .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let by: Option<Uuid> = row.try_get(5)?;
    let label: Option<String> = row.try_get(6)?;
    let share: Option<Uuid> = row.try_get(7)?;
    let room = RoomRow {
        room_id: row.try_get(0)?,
        base: row.try_get(1)?,
        form: row.try_get(2)?,
        state: SealedSecret {
            bytes: row.try_get(3)?,
            master_key_id: row.try_get(4)?,
        },
        unsaved_by: by.zip(label).map(|(by, label)| (by, label, share)),
    };
    let updates: Vec<(Vec<u8>, i16)> = sqlx::query_as(UPDATES)
        .bind(owner)
        .bind(node)
        .fetch_all(tx.conn())
        .await?;
    let updates = updates
        .into_iter()
        .map(|(bytes, master_key_id)| SealedSecret {
            bytes,
            master_key_id,
        })
        .collect();
    Ok(Some((room, updates)))
}

/// Replaces the whole journal of the file.
pub(crate) async fn put(
    tx: &mut DbTx,
    owner: Uuid,
    node: Uuid,
    room: &RoomRow,
) -> Result<(), DbError> {
    let (by, label, share) = split(room.unsaved_by.as_ref());
    sqlx::query(DELETE_UPDATES)
        .bind(owner)
        .bind(node)
        .execute(tx.conn())
        .await?;
    sqlx::query(PUT)
        .bind(owner)
        .bind(node)
        .bind(room.room_id)
        .bind(room.base)
        .bind(room.form)
        .bind(&room.state.bytes)
        .bind(room.state.master_key_id)
        .bind(by)
        .bind(label)
        .bind(share)
        .execute(tx.conn())
        .await?;
    Ok(())
}

fn split(editor: Option<&Editor>) -> (Option<Uuid>, Option<&str>, Option<Uuid>) {
    editor.map_or((None, None, None), |(by, label, share)| {
        (Some(*by), Some(label.as_str()), *share)
    })
}

/// Fails as a foreign key violation when the file was purged meanwhile.
pub(crate) async fn append(
    tx: &mut DbTx,
    owner: Uuid,
    node: Uuid,
    by: &Editor,
    updates: Vec<SealedSecret>,
) -> Result<(), DbError> {
    let (account, label, share) = split(Some(by));
    let (sealed, keys): (Vec<Vec<u8>>, Vec<i16>) = updates
        .into_iter()
        .map(|update| (update.bytes, update.master_key_id))
        .unzip();
    sqlx::query(APPEND)
        .bind(owner)
        .bind(node)
        .bind(sealed)
        .bind(keys)
        .execute(tx.conn())
        .await?;
    sqlx::query(TOUCH)
        .bind(owner)
        .bind(node)
        .bind(account)
        .bind(label)
        .bind(share)
        .execute(tx.conn())
        .await?;
    Ok(())
}

pub(crate) async fn delete(tx: &mut DbTx, owner: Uuid, node: Uuid) -> Result<(), DbError> {
    sqlx::query(DELETE)
        .bind(owner)
        .bind(node)
        .execute(tx.conn())
        .await?;
    Ok(())
}
