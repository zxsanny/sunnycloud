use rusqlite::{Connection, OptionalExtension, Row};

use super::super::{MergeKind, NewPair, Pair, PairState};
use super::entries::{conversion_failure, uuid_from_blob};

pub(in crate::local_index) fn insert(conn: &Connection, pair: &NewPair) -> rusqlite::Result<i64> {
    conn.prepare_cached(
        "INSERT INTO pair (server_node_id, local_root, rules, root_sentinel, case_insensitive, state, \
         merge_owed) VALUES (?1, ?2, ?3, ?4, ?5, 'active', ?6)",
    )?
    .execute(rusqlite::params![
        pair.server_node_id.as_bytes().as_slice(),
        pair.local_root,
        pair.rules,
        pair.root_sentinel,
        pair.case_insensitive,
        MergeKind::KeepAll.as_str(),
    ])?;
    Ok(conn.last_insert_rowid())
}

pub(in crate::local_index) fn get(conn: &Connection, id: i64) -> rusqlite::Result<Option<Pair>> {
    conn.prepare_cached(
        "SELECT id, server_node_id, local_root, rules, root_sentinel, case_insensitive, state, hold_detail, \
         merge_owed FROM pair WHERE id = ?1",
    )?
    .query_row([id], from_row)
    .optional()
}

pub(in crate::local_index) fn ids(conn: &Connection) -> rusqlite::Result<Vec<i64>> {
    conn.prepare_cached("SELECT id FROM pair ORDER BY id")?
        .query_map([], |row| row.get(0))?
        .collect()
}

pub(in crate::local_index) fn case_insensitive(
    conn: &Connection,
    id: i64,
) -> rusqlite::Result<Option<bool>> {
    conn.prepare_cached("SELECT case_insensitive FROM pair WHERE id = ?1")?
        .query_row([id], |row| row.get(0))
        .optional()
}

/// Returns whether the pair exists.
pub(in crate::local_index) fn set_rules(
    conn: &Connection,
    id: i64,
    rules: &str,
) -> rusqlite::Result<bool> {
    let changed = conn
        .prepare_cached(
            "UPDATE pair SET rules = ?2, merge_owed = COALESCE(merge_owed, ?3) WHERE id = ?1",
        )?
        .execute(rusqlite::params![
            id,
            rules,
            MergeKind::FollowDeletes.as_str()
        ])?;
    Ok(changed == 1)
}

/// Returns whether the pair existed. What belongs to it goes with it.
pub(in crate::local_index) fn remove(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    let removed = conn
        .prepare_cached("DELETE FROM pair WHERE id = ?1")?
        .execute([id])?;
    Ok(removed == 1)
}

/// Returns whether the pair exists.
pub(in crate::local_index) fn set_state(
    conn: &Connection,
    id: i64,
    state: PairState,
    hold_detail: Option<&str>,
) -> rusqlite::Result<bool> {
    let changed = conn
        .prepare_cached("UPDATE pair SET state = ?2, hold_detail = ?3 WHERE id = ?1")?
        .execute(rusqlite::params![id, state.as_str(), hold_detail])?;
    Ok(changed == 1)
}

/// Every pair owes a merge now. One that already owes a merge that deletes nothing does that one.
pub(in crate::local_index) fn owe_merge(
    conn: &Connection,
    kind: MergeKind,
) -> rusqlite::Result<()> {
    conn.prepare_cached("UPDATE pair SET merge_owed = ?1 WHERE merge_owed IS NOT ?2")?
        .execute([kind.as_str(), MergeKind::KeepAll.as_str()])?;
    Ok(())
}

pub(in crate::local_index) fn merged(conn: &Connection, id: i64) -> rusqlite::Result<()> {
    conn.prepare_cached("UPDATE pair SET merge_owed = NULL WHERE id = ?1")?
        .execute([id])?;
    Ok(())
}

fn from_row(row: &Row<'_>) -> rusqlite::Result<Pair> {
    let state: String = row.get(6)?;
    Ok(Pair {
        id: row.get(0)?,
        server_node_id: uuid_from_blob(&row.get::<_, Vec<u8>>(1)?, 1)?,
        local_root: row.get(2)?,
        rules: row.get(3)?,
        root_sentinel: row.get(4)?,
        case_insensitive: row.get(5)?,
        state: PairState::parse(&state).ok_or_else(|| conversion_failure(6, "pair state"))?,
        hold_detail: row.get(7)?,
        merge_owed: row
            .get::<_, Option<String>>(8)?
            .map(|text| MergeKind::parse(&text).ok_or_else(|| conversion_failure(8, "merge kind")))
            .transpose()?,
    })
}
