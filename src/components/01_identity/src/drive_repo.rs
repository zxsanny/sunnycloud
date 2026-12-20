//! The `google_drive_connections` rows (AZ-4722), always in the person's own scope. A connect and a disconnect
//! write their mandatory audit event in the same transaction (AZ-4732).

use sc_audit::{AuditEvent, AuditWriter};
use sc_clock::Timestamp;
use sc_db::{Db, DbError, RunError, Scope};
use uuid::Uuid;

use crate::audit_events::TxError;

pub(crate) struct StoredConnection {
    pub google_email: String,
    pub sealed_refresh_token: Vec<u8>,
    pub master_key_id: i16,
    pub reconnect_needed: bool,
    pub connected_at: Timestamp,
}

pub(crate) struct NewConnection<'a> {
    pub account_id: Uuid,
    pub google_email: &'a str,
    pub sealed_refresh_token: &'a [u8],
    pub master_key_id: i16,
    pub connected_at: Timestamp,
}

const UPSERT: &str = "INSERT INTO google_drive_connections \
    (account_id, google_email, sealed_refresh_token, master_key_id, state, connected_at) \
    VALUES ($1, $2, $3, $4, 'connected', 'epoch'::timestamptz + $5::bigint * interval '1 microsecond') \
    ON CONFLICT (account_id) DO UPDATE SET google_email = EXCLUDED.google_email, \
    sealed_refresh_token = EXCLUDED.sealed_refresh_token, master_key_id = EXCLUDED.master_key_id, \
    state = 'connected', connected_at = EXCLUDED.connected_at";

const FIND: &str = "SELECT google_email, sealed_refresh_token, master_key_id, state, \
    (extract(epoch FROM connected_at) * 1000000)::bigint FROM google_drive_connections WHERE account_id = $1";

const DELETE: &str = "DELETE FROM google_drive_connections WHERE account_id = $1 \
    RETURNING sealed_refresh_token, master_key_id";

// The erase's delete (AZ-4732): only while the account is being erased, so it never touches a live account.
const DELETE_IF_DELETING: &str = "DELETE FROM google_drive_connections WHERE account_id = $1 \
    AND EXISTS (SELECT 1 FROM accounts WHERE id = $1 AND state = 'deleting') \
    RETURNING sealed_refresh_token, master_key_id";

// Guarded by the token the caller read: a connection made again meanwhile is left alone.
const MARK_RECONNECT_NEEDED: &str = "UPDATE google_drive_connections SET state = 'reconnect_needed' \
    WHERE account_id = $1 AND sealed_refresh_token = $2";

const REPLACE_TOKEN: &str = "UPDATE google_drive_connections SET sealed_refresh_token = $3, master_key_id = $4 \
    WHERE account_id = $1 AND sealed_refresh_token = $2";

type Row = (String, Vec<u8>, i16, String, i64);

/// Inserts the connection, or replaces the person's earlier one, with its audit event.
pub(crate) async fn upsert(
    db: &Db,
    audit: &AuditWriter,
    row: NewConnection<'_>,
    event: AuditEvent,
) -> Result<(), RunError<TxError>> {
    db.run(Scope::Account(row.account_id), async |tx| {
        sqlx::query(UPSERT)
            .bind(row.account_id)
            .bind(row.google_email)
            .bind(row.sealed_refresh_token)
            .bind(row.master_key_id)
            .bind(row.connected_at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        audit.record_in(tx, event).await?;
        Ok::<_, TxError>(())
    })
    .await
}

pub(crate) async fn find(
    db: &Db,
    account: Uuid,
) -> Result<Option<StoredConnection>, RunError<DbError>> {
    let row = db
        .run(Scope::Account(account), async |tx| {
            sqlx::query_as::<_, Row>(FIND)
                .bind(account)
                .fetch_optional(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(row.map(
        |(google_email, sealed_refresh_token, master_key_id, state, connected_at)| {
            StoredConnection {
                google_email,
                sealed_refresh_token,
                master_key_id,
                reconnect_needed: state == "reconnect_needed",
                connected_at: Timestamp::from_unix_micros(connected_at),
            }
        },
    ))
}

/// Deletes the connection and writes `event` with it; its sealed token and key id, or `None` (and no event) when
/// there was none.
pub(crate) async fn delete(
    db: &Db,
    audit: &AuditWriter,
    account: Uuid,
    event: AuditEvent,
) -> Result<Option<(Vec<u8>, i16)>, RunError<TxError>> {
    db.run(Scope::Account(account), async |tx| {
        let row = sqlx::query_as::<_, (Vec<u8>, i16)>(DELETE)
            .bind(account)
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)?;
        if row.is_some() {
            audit.record_in(tx, event).await?;
        }
        Ok::<_, TxError>(row)
    })
    .await
}

/// Deletes the connection of an account in `deleting`; its sealed token and key id, or `None` when the account is
/// in another state or has none.
pub(crate) async fn delete_if_deleting(
    db: &Db,
    account: Uuid,
) -> Result<Option<(Vec<u8>, i16)>, RunError<DbError>> {
    db.run(Scope::Account(account), async |tx| {
        sqlx::query_as::<_, (Vec<u8>, i16)>(DELETE_IF_DELETING)
            .bind(account)
            .fetch_optional(tx.conn())
            .await
            .map_err(DbError::from)
    })
    .await
}

pub(crate) async fn mark_reconnect_needed(
    db: &Db,
    account: Uuid,
    sealed_refresh_token: &[u8],
) -> Result<(), RunError<DbError>> {
    db.run(Scope::Account(account), async |tx| {
        sqlx::query(MARK_RECONNECT_NEEDED)
            .bind(account)
            .bind(sealed_refresh_token)
            .execute(tx.conn())
            .await
            .map(drop)
            .map_err(DbError::from)
    })
    .await
}

/// Stores the token Google rotated in place of the one the caller read.
pub(crate) async fn replace_token(
    db: &Db,
    account: Uuid,
    previous: &[u8],
    sealed_refresh_token: &[u8],
    master_key_id: i16,
) -> Result<(), RunError<DbError>> {
    db.run(Scope::Account(account), async |tx| {
        sqlx::query(REPLACE_TOKEN)
            .bind(account)
            .bind(previous)
            .bind(sealed_refresh_token)
            .bind(master_key_id)
            .execute(tx.conn())
            .await
            .map(drop)
            .map_err(DbError::from)
    })
    .await
}
