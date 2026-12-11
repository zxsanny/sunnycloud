use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use super::super::KeptRow;
use super::entries::{conversion_failure, uuid_from_blob};

pub(in crate::local_index) fn get(
    conn: &Connection,
    pair_id: i64,
    node_id: Uuid,
) -> rusqlite::Result<Option<KeptRow>> {
    conn.prepare_cached("SELECT item, relist FROM kept_row WHERE pair_id = ?1 AND node_id = ?2")?
        .query_row(params![pair_id, node_id.as_bytes().as_slice()], from_row)
        .optional()
}

pub(in crate::local_index) fn of_pair(
    conn: &Connection,
    pair_id: i64,
) -> rusqlite::Result<Vec<KeptRow>> {
    conn.prepare_cached("SELECT item, relist FROM kept_row WHERE pair_id = ?1")?
        .query_map([pair_id], from_row)?
        .collect()
}

pub(in crate::local_index) fn put(
    conn: &Connection,
    pair_id: i64,
    row: &KeptRow,
) -> rusqlite::Result<()> {
    let item = serde_json::to_string(&row.item)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
    conn.prepare_cached(
        "INSERT INTO kept_row (pair_id, node_id, item, relist) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (pair_id, node_id) DO UPDATE SET item = excluded.item, relist = excluded.relist",
    )?
    .execute(params![
        pair_id,
        row.item.node_id.as_bytes().as_slice(),
        item,
        row.relist,
    ])?;
    Ok(())
}

pub(in crate::local_index) fn delete(
    conn: &Connection,
    pair_id: i64,
    node_id: Uuid,
) -> rusqlite::Result<()> {
    conn.prepare_cached("DELETE FROM kept_row WHERE pair_id = ?1 AND node_id = ?2")?
        .execute(params![pair_id, node_id.as_bytes().as_slice()])?;
    Ok(())
}

pub(in crate::local_index) fn delete_all(conn: &Connection, pair_id: i64) -> rusqlite::Result<()> {
    conn.prepare_cached("DELETE FROM kept_row WHERE pair_id = ?1")?
        .execute([pair_id])?;
    Ok(())
}

pub(in crate::local_index) fn set_undo(
    conn: &Connection,
    pair_id: i64,
    node_id: Uuid,
    undo: Option<&str>,
) -> rusqlite::Result<()> {
    conn.prepare_cached("UPDATE kept_row SET undo = ?3 WHERE pair_id = ?1 AND node_id = ?2")?
        .execute(params![pair_id, node_id.as_bytes().as_slice(), undo])?;
    Ok(())
}

pub(in crate::local_index) fn undo(
    conn: &Connection,
    pair_id: i64,
    node_id: Uuid,
) -> rusqlite::Result<Option<String>> {
    conn.prepare_cached("SELECT undo FROM kept_row WHERE pair_id = ?1 AND node_id = ?2")?
        .query_row(params![pair_id, node_id.as_bytes().as_slice()], |row| {
            row.get(0)
        })
        .optional()
        .map(Option::flatten)
}

/// The nodes whose download was being put in place when the daemon stopped.
pub(in crate::local_index) fn with_undo(
    conn: &Connection,
    pair_id: i64,
) -> rusqlite::Result<Vec<Uuid>> {
    conn.prepare_cached("SELECT node_id FROM kept_row WHERE pair_id = ?1 AND undo IS NOT NULL")?
        .query_map([pair_id], |row| {
            uuid_from_blob(&row.get::<_, Vec<u8>>(0)?, 0)
        })?
        .collect()
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<KeptRow> {
    Ok(KeptRow {
        item: serde_json::from_str(&row.get::<_, String>(0)?)
            .map_err(|_| conversion_failure(0, "feed row"))?,
        relist: row.get(1)?,
    })
}
