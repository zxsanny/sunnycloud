//! The `provider_sign_in_grants` rows (AZ-4824). A sign-in writes its row in its own transaction, in the account's
//! scope; the check job works through every account, so its statements run in system scope.
//!
//! Lock order of everything that ends or starts sign-ins of an account: account row, grant rows, device grants, sessions
//! and device tokens.

use sc_audit::AuditWriter;
use sc_clock::Timestamp;
use sc_db::{Db, DbError, DbTx, RunError};
use uuid::Uuid;

use crate::account_repo;
use crate::audit_events::{self, TxError};
use crate::auth_repo::KnownIdentity;
use crate::device_grant_repo;
use crate::session_repo;

/// The stored revoke reason of credentials that a provider's refusal ended.
const REVOKE_REASON: &str = "provider_refused";

/// A provider's token, sealed, with the client it belongs to: what a sign-in stores.
pub(crate) struct SealedGrant {
    pub issuer: String,
    pub client_id: String,
    pub sealed_refresh_token: Vec<u8>,
    pub master_key_id: i16,
    pub next_check_at: Timestamp,
}

/// A row the job claimed.
pub(crate) struct DueGrant {
    pub identity_id: Uuid,
    pub account_id: Uuid,
    pub sealed_refresh_token: Vec<u8>,
    pub master_key_id: i16,
}

/// The provider key, issuer and client id of a provider that is checked now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CheckedClient {
    pub provider: String,
    pub issuer: String,
    pub client_id: String,
}

const KEEP: &str = "INSERT INTO provider_sign_in_grants \
    (identity_id, account_id, issuer, client_id, state, sealed_refresh_token, master_key_id, confirmed_at, next_check_at) \
    VALUES ($1, $2, $3, $4, 'active', $5, $6, 'epoch'::timestamptz + $7::bigint * interval '1 microsecond', \
    'epoch'::timestamptz + $8::bigint * interval '1 microsecond') \
    ON CONFLICT (identity_id) DO UPDATE SET issuer = EXCLUDED.issuer, client_id = EXCLUDED.client_id, \
    state = 'active', sealed_refresh_token = EXCLUDED.sealed_refresh_token, master_key_id = EXCLUDED.master_key_id, \
    confirmed_at = EXCLUDED.confirmed_at, refused_at = NULL, next_check_at = EXCLUDED.next_check_at";

const FORGET_IDENTITY: &str = "DELETE FROM provider_sign_in_grants WHERE identity_id = $1";

const LIFT_REFUSALS_OF_ACCOUNT: &str =
    "DELETE FROM provider_sign_in_grants WHERE account_id = $1 AND state = 'refused'";

const ANY_REFUSED: &str = "SELECT EXISTS (SELECT 1 FROM provider_sign_in_grants WHERE account_id = $1 AND state = 'refused')";

// The claim moves the row's next check first, so a second job skips it, and a check that dies or gets no answer is
// repeated after the retry delay without another write.
const CLAIM_DUE: &str = "UPDATE provider_sign_in_grants \
    SET next_check_at = 'epoch'::timestamptz + $5::bigint * interval '1 microsecond' \
    WHERE identity_id = (SELECT g.identity_id FROM provider_sign_in_grants g \
        JOIN identities i ON i.id = g.identity_id JOIN accounts a ON a.id = g.account_id \
        WHERE g.state = 'active' AND a.state <> 'deleting' AND i.provider = $1 AND g.issuer = $2 AND g.client_id = $3 \
        AND g.next_check_at <= 'epoch'::timestamptz + $4::bigint * interval '1 microsecond' \
        ORDER BY g.next_check_at LIMIT 1 FOR UPDATE OF g SKIP LOCKED) \
    RETURNING identity_id, account_id, sealed_refresh_token, master_key_id";

// The three guarded by the token the caller read: a sign-in made meanwhile is left alone.
const CONFIRM: &str = "UPDATE provider_sign_in_grants SET sealed_refresh_token = $3, master_key_id = $4, \
    confirmed_at = 'epoch'::timestamptz + $5::bigint * interval '1 microsecond', \
    next_check_at = 'epoch'::timestamptz + $6::bigint * interval '1 microsecond' \
    WHERE identity_id = $1 AND sealed_refresh_token = $2";

const MARK_REFUSED: &str = "UPDATE provider_sign_in_grants SET state = 'refused', sealed_refresh_token = NULL, \
    master_key_id = NULL, refused_at = 'epoch'::timestamptz + $3::bigint * interval '1 microsecond' \
    WHERE identity_id = $1 AND sealed_refresh_token = $2";

const FORGET_CONFIRMATION: &str = "UPDATE provider_sign_in_grants SET confirmed_at = NULL \
    WHERE identity_id = $1 AND sealed_refresh_token = $2";

const FORGET_UNCHECKED: &str = "UPDATE provider_sign_in_grants g SET confirmed_at = NULL FROM identities i \
    WHERE i.id = g.identity_id AND g.state = 'active' AND g.confirmed_at IS NOT NULL AND NOT EXISTS ( \
        SELECT 1 FROM unnest($1::text[], $2::text[], $3::text[]) AS c (provider, issuer, client_id) \
        WHERE c.provider = i.provider AND c.issuer = g.issuer AND c.client_id = g.client_id)";

// `NO KEY UPDATE` waits for a sign-in under way (it holds `FOR SHARE`) and leaves `FOR KEY SHARE` free: a device token
// being minted holds its grant row and needs that lock for its foreign key.
const LOCK_FOR_REFUSAL: &str = "SELECT id FROM accounts WHERE id = $1 FOR NO KEY UPDATE";

/// Stores what a completed sign-in brought. Without a new token the row goes: the provider has just accepted the person,
/// so a refusal is over, and the answer to an older token must not end this sign-in.
pub(crate) async fn keep(
    tx: &mut DbTx,
    identity: Uuid,
    account: Uuid,
    grant: Option<&SealedGrant>,
    at: Timestamp,
) -> Result<(), DbError> {
    let query = match grant {
        Some(grant) => sqlx::query(KEEP)
            .bind(identity)
            .bind(account)
            .bind(&grant.issuer)
            .bind(&grant.client_id)
            .bind(&grant.sealed_refresh_token)
            .bind(grant.master_key_id)
            .bind(at.as_unix_micros())
            .bind(grant.next_check_at.as_unix_micros()),
        None => sqlx::query(FORGET_IDENTITY).bind(identity),
    };
    query.execute(tx.conn()).await.map(drop)?;
    Ok(())
}

/// Whether a provider refused any sign-in of `account`; read under a lock of the account row.
pub(crate) async fn any_refused(tx: &mut DbTx, account: Uuid) -> Result<bool, DbError> {
    Ok(sqlx::query_scalar(ANY_REFUSED)
        .bind(account)
        .fetch_one(tx.conn())
        .await?)
}

/// Whether a sign-in may start a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Admission {
    Admitted,
    /// The provider of another identity of the account refused the person (AZ-4824).
    OtherRefused,
}

/// First in the transaction that starts a session or stores a login code: keeps what the provider gave, which ends a
/// refusal of this identity, then looks for a refusal of another. The shared account lock makes a refusal under way
/// finish first, and a later one see what this transaction adds.
pub(crate) async fn admit(
    tx: &mut DbTx,
    identity: &KnownIdentity,
    grant: Option<&SealedGrant>,
    at: Timestamp,
) -> Result<Admission, DbError> {
    let (id, account) = (identity.identity_id, identity.account_id);
    account_repo::state_shared(tx, account).await?;
    keep(tx, id, account, grant, at).await?;
    Ok(if any_refused(tx, account).await? {
        Admission::OtherRefused
    } else {
        Admission::Admitted
    })
}

/// An admin lets the person in again: every refusal of the account is forgotten.
pub(crate) async fn lift_refusals(tx: &mut DbTx, account: Uuid) -> Result<(), DbError> {
    sqlx::query(LIFT_REFUSALS_OF_ACCOUNT)
        .bind(account)
        .execute(tx.conn())
        .await
        .map(drop)?;
    Ok(())
}

/// Rows whose provider, issuer or client is no longer one that is checked lose their confirmation, so nobody reads
/// them as checked.
pub(crate) async fn forget_unchecked(
    db: &Db,
    clients: &[CheckedClient],
) -> Result<(), RunError<DbError>> {
    let column = |of: fn(&CheckedClient) -> &String| clients.iter().map(of).cloned().collect();
    let (providers, issuers, client_ids): (Vec<String>, Vec<String>, Vec<String>) = (
        column(|client| &client.provider),
        column(|client| &client.issuer),
        column(|client| &client.client_id),
    );
    db.run_system("sign_in_check", async |tx| {
        sqlx::query(FORGET_UNCHECKED)
            .bind(providers)
            .bind(issuers)
            .bind(client_ids)
            .execute(tx.conn())
            .await
            .map(drop)
            .map_err(DbError::from)
    })
    .await
}

/// Claims the row of `client` that is due longest, or `None`. It is due again at `retry_at` unless its answer says
/// otherwise.
pub(crate) async fn claim_due(
    db: &Db,
    client: &CheckedClient,
    now: Timestamp,
    retry_at: Timestamp,
) -> Result<Option<DueGrant>, RunError<DbError>> {
    let row = db
        .run_system("sign_in_check", async |tx| {
            sqlx::query_as::<_, (Uuid, Uuid, Vec<u8>, i16)>(CLAIM_DUE)
                .bind(&client.provider)
                .bind(&client.issuer)
                .bind(&client.client_id)
                .bind(now.as_unix_micros())
                .bind(retry_at.as_unix_micros())
                .fetch_optional(tx.conn())
                .await
                .map_err(DbError::from)
        })
        .await?;
    Ok(row.map(
        |(identity_id, account_id, sealed_refresh_token, master_key_id)| DueGrant {
            identity_id,
            account_id,
            sealed_refresh_token,
            master_key_id,
        },
    ))
}

/// The provider confirmed the sign-in: the token to use next (the same, or the one it was replaced by) and the times.
pub(crate) async fn confirm(
    db: &Db,
    due: &DueGrant,
    next: (&[u8], i16),
    at: Timestamp,
    next_check_at: Timestamp,
) -> Result<(), RunError<DbError>> {
    db.run_system("sign_in_check", async |tx| {
        sqlx::query(CONFIRM)
            .bind(due.identity_id)
            .bind(&due.sealed_refresh_token)
            .bind(next.0)
            .bind(next.1)
            .bind(at.as_unix_micros())
            .bind(next_check_at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map(drop)
            .map_err(DbError::from)
    })
    .await
}

/// The stored token cannot be used: the person counts as not checked until their next sign-in.
pub(crate) async fn forget_confirmation(db: &Db, due: &DueGrant) -> Result<(), RunError<DbError>> {
    db.run_system("sign_in_check", async |tx| {
        sqlx::query(FORGET_CONFIRMATION)
            .bind(due.identity_id)
            .bind(&due.sealed_refresh_token)
            .execute(tx.conn())
            .await
            .map(drop)
            .map_err(DbError::from)
    })
    .await
}

/// The provider refused the sign-in: marks the identity and ends every credential of the account, with the mandatory
/// audit event, in one transaction. A login code still open gives no session while the refusal stands. `false`, and nothing changed, when the person has signed in again meanwhile.
pub(crate) async fn refuse(
    db: &Db,
    audit: &AuditWriter,
    due: &DueGrant,
    at: Timestamp,
) -> Result<bool, RunError<TxError>> {
    let account = due.account_id;
    db.run_system("sign_in_check", async |tx| {
        sqlx::query(LOCK_FOR_REFUSAL)
            .bind(account)
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        let marked = sqlx::query(MARK_REFUSED)
            .bind(due.identity_id)
            .bind(&due.sealed_refresh_token)
            .bind(at.as_unix_micros())
            .execute(tx.conn())
            .await
            .map_err(DbError::from)?;
        if marked.rows_affected() == 0 {
            return Ok(false);
        }
        device_grant_repo::end_devices(tx, account, at, REVOKE_REASON).await?;
        session_repo::revoke_all(tx, account, at, REVOKE_REASON).await?;
        let event = audit_events::sign_in_refused(account, due.identity_id, REVOKE_REASON);
        audit.record_in(tx, event).await?;
        Ok::<_, TxError>(true)
    })
    .await
}
