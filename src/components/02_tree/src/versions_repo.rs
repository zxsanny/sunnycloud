//! Statements of the version history (ADR-026). Every statement names `account_id`. An earlier version is a revision of
//! the file whose blob still waits in the collection queue and is not due yet.

use contracts::FileVersion;
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use sqlx::Row;
use sqlx::postgres::PgRow;
use uuid::Uuid;

macro_rules! versions {
    ($rest:literal) => {
        concat!(
            "SELECT r.id, r.size, (extract(epoch FROM r.created_at) * 1000000)::bigint, \
             CASE WHEN r.id = n.current_revision_id THEN NULL \
             ELSE (extract(epoch FROM g.due_at) * 1000000)::bigint END, r.created_by, r.upload_link_id \
             FROM revisions r JOIN nodes n ON n.id = r.node_id AND n.account_id = r.account_id \
             LEFT JOIN blob_gc g ON g.blob_id = r.blob_id AND g.account_id = r.account_id \
             WHERE r.account_id = $1 AND r.node_id = $2 ",
            $rest
        )
    };
}

// Served by `revisions_node_id_created_at_idx`.
const EARLIER: &str = versions!(
    "AND r.id IS DISTINCT FROM n.current_revision_id \
     AND g.due_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
     AND ($4::bigint IS NULL OR (r.created_at, r.id) < \
     ('epoch'::timestamptz + $4::bigint * interval '1 microsecond', $5)) \
     ORDER BY r.created_at DESC, r.id DESC LIMIT $6"
);

const CURRENT: &str = versions!("AND r.id = n.current_revision_id");

const ONE: &str = versions!(
    "AND r.id = $4 AND (r.id = n.current_revision_id \
     OR g.due_at > 'epoch'::timestamptz + $3::bigint * interval '1 microsecond')"
);

/// The earlier versions kept at `now`, newest first, after the `(created_at, id)` key.
pub(crate) async fn earlier(
    tx: &mut DbTx,
    account: Uuid,
    node: Uuid,
    now: Timestamp,
    after: Option<(Timestamp, Uuid)>,
    limit: u32,
) -> Result<Vec<FileVersion>, DbError> {
    let rows = sqlx::query(EARLIER)
        .bind(account)
        .bind(node)
        .bind(now.as_unix_micros())
        .bind(after.map(|(at, _)| at.as_unix_micros()))
        .bind(after.map(|(_, id)| id))
        .bind(i64::from(limit))
        .fetch_all(tx.conn())
        .await?;
    rows.iter().map(version).collect()
}

pub(crate) async fn current(
    tx: &mut DbTx,
    account: Uuid,
    node: Uuid,
) -> Result<Option<FileVersion>, DbError> {
    let row = sqlx::query(CURRENT)
        .bind(account)
        .bind(node)
        .fetch_optional(tx.conn())
        .await?;
    row.as_ref().map(version).transpose()
}

/// The current version, or an earlier one kept at `now`.
pub(crate) async fn one(
    tx: &mut DbTx,
    account: Uuid,
    node: Uuid,
    now: Timestamp,
    revision: Uuid,
) -> Result<Option<FileVersion>, DbError> {
    let row = sqlx::query(ONE)
        .bind(account)
        .bind(node)
        .bind(now.as_unix_micros())
        .bind(revision)
        .fetch_optional(tx.conn())
        .await?;
    row.as_ref().map(version).transpose()
}

fn version(row: &PgRow) -> Result<FileVersion, DbError> {
    Ok(FileVersion {
        revision_id: row.try_get(0)?,
        size: row.try_get(1)?,
        created_at: Timestamp::from_unix_micros(row.try_get(2)?),
        kept_until: row
            .try_get::<Option<i64>, _>(3)?
            .map(Timestamp::from_unix_micros),
        author: row.try_get(4)?,
        upload_link: row.try_get(5)?,
    })
}
