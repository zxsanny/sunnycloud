//! The statements on account rows and on the rows that belong to an account. Each runs on the caller's
//! transaction; the ones that change an account first take its row lock (`lock`).

use contracts::Person;
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use thiserror::Error;
use uuid::Uuid;

const INSERT_ACCOUNT: &str = "INSERT INTO accounts (id, state, created_at, display_name, role) \
    VALUES ($1, 'active', 'epoch'::timestamptz + $2::bigint * interval '1 microsecond', $3, $4)";

const INSERT_IDENTITY: &str = "INSERT INTO identities \
    (id, account_id, provider, provider_user_id, email, email_verified, created_at) \
    VALUES ($1, $2, $3, $4, $5, $6, 'epoch'::timestamptz + $7::bigint * interval '1 microsecond')";

/// The unique key an identity insert hits when the same provider identity was registered concurrently.
pub(crate) const IDENTITY_KEY: &str = "identities_provider_provider_user_id_key";

const OWNED_IDENTITY: &str = "SELECT id FROM identities \
    WHERE account_id = $1 AND provider = $2 AND provider_user_id = $3";

const ANY_ACCOUNT: &str = "SELECT EXISTS (SELECT 1 FROM accounts)";
// People only: a team is no sign-up (ADR-022).
const COUNT_ACCOUNTS: &str = "SELECT count(*) FROM accounts WHERE kind = 'person'";

const TOUCH_IDENTITY: &str = "UPDATE identities \
    SET last_login_at = 'epoch'::timestamptz + $2::bigint * interval '1 microsecond' WHERE id = $1";

const KEEP_EMAIL: &str = "UPDATE identities SET email = $2, email_verified = $2 IS NOT NULL \
    WHERE id = $1 AND email IS DISTINCT FROM $2";

const MAIL_ADDRESS: &str = "SELECT email FROM identities \
    WHERE account_id = $1 AND email IS NOT NULL AND email_verified \
    ORDER BY last_login_at DESC NULLS LAST, created_at LIMIT 1";

const LOCK_STATE: &str = "SELECT state FROM accounts WHERE id = $1 FOR UPDATE";

// An identity is bound to a person only: nobody signs in as a team (ADR-022).
const LOCK_PERSON: &str = "SELECT state FROM accounts WHERE id = $1 AND kind = 'person' FOR UPDATE";

// The purger's claim: a second purger skips the row instead of waiting. `NO KEY UPDATE` leaves `FOR KEY SHARE`
// free, which a foreign-key check of an insert referencing the account takes on another connection.
const LOCK_DELETING: &str = "SELECT id FROM accounts WHERE id = $1 AND state = 'deleting' \
    FOR NO KEY UPDATE SKIP LOCKED";

const LOCK_ROLE_STATE: &str = "SELECT role, state FROM accounts WHERE id = $1 FOR UPDATE";

// Before the identities: the reference is ON DELETE RESTRICT.
const DELETE_SIGN_IN_GRANTS: &str = "DELETE FROM provider_sign_in_grants WHERE account_id = $1";

const DELETE_IDENTITIES: &str = "DELETE FROM identities WHERE account_id = $1";

/// Sets the role and says whether it changed: `old` is the row as it was before this statement (its lock is the
/// update's own), so an unknown account returns no row.
const SET_ROLE: &str = "WITH old AS (SELECT id, role FROM accounts WHERE id = $1 FOR UPDATE) \
     UPDATE accounts a SET role = $2 FROM old WHERE a.id = old.id RETURNING old.role <> $2";

const SET_STATE: &str = "UPDATE accounts SET state = $2 WHERE id = $1";

// A repeated call keeps the time of the first request.
const MARK_DELETING: &str = "UPDATE accounts SET state = 'deleting', deletion_requested_at = \
    COALESCE(deletion_requested_at, 'epoch'::timestamptz + $2::bigint * interval '1 microsecond') WHERE id = $1";

// Ordered by id so that two callers locking the set take the rows in the same order.
const ACTIVE_ADMINS: &str =
    "SELECT id FROM accounts WHERE role = 'admin' AND state = 'active' ORDER BY id FOR UPDATE";

// The SQLSTATEs of a lost lock race: deadlock_detected, lock_not_available, serialization_failure.
const LOCK_CONFLICT: [&str; 3] = ["40P01", "55P03", "40001"];

const LIST: &str = "SELECT a.id, a.display_name, a.role, a.state, \
    (SELECT (extract(epoch FROM max(i.last_login_at)) * 1000000)::bigint FROM identities i \
     WHERE i.account_id = a.id), \
    (extract(epoch FROM a.deletion_requested_at) * 1000000)::bigint, \
    (extract(epoch FROM g.confirmed_at) * 1000000)::bigint, (extract(epoch FROM g.refused_at) * 1000000)::bigint \
    FROM accounts a CROSS JOIN LATERAL (SELECT min(confirmed_at) AS confirmed_at, max(refused_at) AS refused_at \
    FROM provider_sign_in_grants WHERE account_id = a.id) g WHERE ($1::text IS NULL OR a.role = $1) AND ($2::text IS NULL OR a.state = $2) \
    AND (NOT $5 OR a.kind = 'person') ORDER BY a.created_at, a.id LIMIT $3 OFFSET $4";

// Children before the account row: every reference to it is ON DELETE RESTRICT.
const DELETE_OWNED: [&str; 7] = [
    "DELETE FROM google_drive_connections WHERE account_id = $1",
    "DELETE FROM login_codes WHERE account_id = $1",
    "DELETE FROM device_grants WHERE account_id = $1",
    "DELETE FROM device_tokens WHERE account_id = $1",
    "DELETE FROM sessions WHERE account_id = $1",
    DELETE_SIGN_IN_GRANTS,
    DELETE_IDENTITIES,
];

const DELETE_ACCOUNT: &str = "DELETE FROM accounts WHERE id = $1";

// The date only of a name that another account has too, in any state: both can be in a list of members. The collation is
// named because the database's own may fold ASCII letters only.
macro_rules! select_people {
    ($rest:literal) => {
        concat!(
            "SELECT id, display_name, state = 'active', \
             CASE WHEN EXISTS (SELECT 1 FROM accounts other WHERE other.id <> accounts.id \
             AND lower(other.display_name COLLATE \"pg_c_utf8\") = lower(accounts.display_name COLLATE \"pg_c_utf8\")) \
             THEN (extract(epoch FROM created_at) * 1000000)::bigint END FROM accounts ",
            $rest
        )
    };
}

// `strpos` takes the text as it is, so `%` and `_` are ordinary characters.
const FIND_PEOPLE: &str = select_people!(
    "WHERE state = 'active' AND kind = 'person' AND id <> $1 \
     AND strpos(lower(display_name COLLATE \"pg_c_utf8\"), lower($2 COLLATE \"pg_c_utf8\")) > 0 \
     ORDER BY lower(display_name COLLATE \"pg_c_utf8\"), id LIMIT $3"
);

const DESCRIBE_PEOPLE: &str = select_people!("WHERE id = ANY($1)");

const DISPLAY_NAME: &str = "SELECT display_name FROM accounts WHERE id = $1";

const IDENTITIES_OF: &str = "SELECT provider, email, (extract(epoch FROM last_login_at) * 1000000)::bigint \
     FROM identities WHERE account_id = $1 ORDER BY created_at, id";

/// A listed account, undecided: role and state are the stored text.
pub(crate) struct ListedAccount {
    pub id: Uuid,
    pub display_name: String,
    pub role: String,
    pub state: String,
    pub last_login_micros: Option<i64>,
    pub deletion_requested_micros: Option<i64>,
    pub confirmed_micros: Option<i64>,
    pub refused_micros: Option<i64>,
}

type Micros = Option<i64>;
type ListedTuple = (Uuid, String, String, String, Micros, Micros, Micros, Micros);

// The shared lock makes a concurrent `begin_deletion` (which takes the row for update) wait until this
// transaction ends, and the state read under it cannot change before then.
const STATE_SHARED: &str = "SELECT state FROM accounts WHERE id = $1 FOR SHARE";

/// An active account with the role an invite grants (`user` or `admin`).
pub(crate) async fn insert_account(
    tx: &mut DbTx,
    id: Uuid,
    display_name: &str,
    role: &str,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query(INSERT_ACCOUNT)
        .bind(id)
        .bind(at.as_unix_micros())
        .bind(display_name)
        .bind(role)
        .execute(tx.conn())
        .await
        .map(drop)?;
    Ok(())
}

/// The identity row of a new account. `email` is stored only as read under the email rule (verified, allowlist
/// configured); it is never a lookup key.
pub(crate) struct NewIdentity<'a> {
    pub id: Uuid,
    pub account_id: Uuid,
    pub provider: &'a str,
    pub provider_user_id: &'a str,
    pub email: Option<&'a str>,
    pub created_at: Timestamp,
}

pub(crate) async fn insert_identity(
    tx: &mut DbTx,
    identity: &NewIdentity<'_>,
) -> Result<(), DbError> {
    sqlx::query(INSERT_IDENTITY)
        .bind(identity.id)
        .bind(identity.account_id)
        .bind(identity.provider)
        .bind(identity.provider_user_id)
        .bind(identity.email)
        .bind(identity.email.is_some())
        .bind(identity.created_at.as_unix_micros())
        .execute(tx.conn())
        .await
        .map(drop)?;
    Ok(())
}

/// The id of the identity `(provider, provider_user_id)` when `account` already has it.
pub(crate) async fn owned_identity(
    tx: &mut DbTx,
    account: Uuid,
    provider: &str,
    provider_user_id: &str,
) -> Result<Option<Uuid>, DbError> {
    Ok(sqlx::query_scalar(OWNED_IDENTITY)
        .bind(account)
        .bind(provider)
        .bind(provider_user_id)
        .fetch_optional(tx.conn())
        .await?)
}

/// Whether any account exists (in any state); the setup state of the provider list.
pub(crate) async fn any_account(tx: &mut DbTx) -> Result<bool, DbError> {
    Ok(sqlx::query_scalar(ANY_ACCOUNT).fetch_one(tx.conn()).await?)
}

/// Every account row, deleting ones included: the sign-up cap counts what the server holds.
pub(crate) async fn count_accounts(tx: &mut DbTx) -> Result<i64, DbError> {
    Ok(sqlx::query_scalar(COUNT_ACCOUNTS)
        .fetch_one(tx.conn())
        .await?)
}

pub(crate) async fn touch_identity(
    tx: &mut DbTx,
    identity: Uuid,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query(TOUCH_IDENTITY)
        .bind(identity)
        .bind(at.as_unix_micros())
        .execute(tx.conn())
        .await
        .map(drop)?;
    Ok(())
}

/// The state of `account` read under a shared row lock held until the transaction ends; `None` when the
/// account does not exist.
pub(crate) async fn state_shared(tx: &mut DbTx, account: Uuid) -> Result<Option<String>, DbError> {
    Ok(sqlx::query_scalar::<_, String>(STATE_SHARED)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?)
}

/// Takes the row lock of `account` until the transaction ends and returns its state; `None` when it does not
/// exist. Concurrent guards (shared lock) finish first, later ones wait.
pub(crate) async fn lock(tx: &mut DbTx, account: Uuid) -> Result<Option<String>, DbError> {
    Ok(sqlx::query_scalar::<_, String>(LOCK_STATE)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?)
}

/// Whether this transaction now holds the claim on the `deleting` row of `account`; `false` when another
/// transaction holds it, the account is in another state or does not exist.
pub(crate) async fn lock_deleting(tx: &mut DbTx, account: Uuid) -> Result<bool, DbError> {
    Ok(sqlx::query_scalar::<_, Uuid>(LOCK_DELETING)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?
        .is_some())
}

/// Takes the row lock of `account` and returns its `(role, state)`; `None` when it does not exist.
pub(crate) async fn lock_role_state(
    tx: &mut DbTx,
    account: Uuid,
) -> Result<Option<(String, String)>, DbError> {
    Ok(sqlx::query_as::<_, (String, String)>(LOCK_ROLE_STATE)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?)
}

/// Removes every identity of `account`; the account row stays.
pub(crate) async fn delete_identities(tx: &mut DbTx, account: Uuid) -> Result<(), DbError> {
    sqlx::query(DELETE_SIGN_IN_GRANTS)
        .bind(account)
        .execute(tx.conn())
        .await?;
    sqlx::query(DELETE_IDENTITIES)
        .bind(account)
        .execute(tx.conn())
        .await
        .map(drop)?;
    Ok(())
}

/// Sets the role: `None` for an unknown account, else whether the role changed.
pub(crate) async fn set_role(
    tx: &mut DbTx,
    account: Uuid,
    role: &str,
) -> Result<Option<bool>, DbError> {
    Ok(sqlx::query_scalar(SET_ROLE)
        .bind(account)
        .bind(role)
        .fetch_optional(tx.conn())
        .await?)
}

pub(crate) async fn set_state(tx: &mut DbTx, account: Uuid, state: &str) -> Result<(), DbError> {
    sqlx::query(SET_STATE)
        .bind(account)
        .bind(state)
        .execute(tx.conn())
        .await
        .map(drop)?;
    Ok(())
}

pub(crate) async fn mark_deleting(
    tx: &mut DbTx,
    account: Uuid,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query(MARK_DELETING)
        .bind(account)
        .bind(at.as_unix_micros())
        .execute(tx.conn())
        .await
        .map(drop)?;
    Ok(())
}

/// Failure of one attempt to lock the active admin rows.
#[derive(Debug, Error)]
pub(crate) enum AdminLockError {
    /// The statement lost a lock race; its savepoint was rolled back, so the caller's transaction is usable.
    #[error("lock conflict on the active admin rows (SQLSTATE {0})")]
    Conflict(String),
    #[error(transparent)]
    Db(#[from] DbError),
}

/// Locks the active admin rows inside a savepoint, so that a lost lock race releases what it took and leaves
/// the caller's transaction usable for one more attempt.
pub(crate) async fn lock_active_admins(tx: &mut DbTx) -> Result<Vec<Uuid>, AdminLockError> {
    tx.savepoint(async |tx| select_active_admins(tx).await)
        .await
}

async fn select_active_admins(tx: &mut DbTx) -> Result<Vec<Uuid>, AdminLockError> {
    sqlx::query_scalar::<_, Uuid>(ACTIVE_ADMINS)
        .fetch_all(tx.conn())
        .await
        .map_err(lock_failure)
}

fn lock_failure(error: sqlx::Error) -> AdminLockError {
    let conflict = match &error {
        sqlx::Error::Database(database) => database
            .code()
            .filter(|code| LOCK_CONFLICT.contains(&code.as_ref()))
            .map(|code| code.into_owned()),
        _ => None,
    };
    match conflict {
        Some(code) => AdminLockError::Conflict(code),
        None => AdminLockError::Db(DbError::from(error)),
    }
}

pub(crate) async fn list(
    tx: &mut DbTx,
    filter: &ListFilter<'_>,
    limit: i64,
    offset: i64,
) -> Result<Vec<ListedAccount>, DbError> {
    let rows = sqlx::query_as::<_, ListedTuple>(LIST)
        .bind(filter.role)
        .bind(filter.state)
        .bind(limit)
        .bind(offset)
        .bind(filter.people_only)
        .fetch_all(tx.conn())
        .await?;
    Ok(rows
        .into_iter()
        .map(|row| ListedAccount {
            id: row.0,
            display_name: row.1,
            role: row.2,
            state: row.3,
            last_login_micros: row.4,
            deletion_requested_micros: row.5,
            confirmed_micros: row.6,
            refused_micros: row.7,
        })
        .collect())
}

/// Deletes the account row and everything of identity that belongs to it.
/// The filter of `list`; `None` matches any.
pub(crate) struct ListFilter<'a> {
    pub(crate) role: Option<&'a str>,
    pub(crate) state: Option<&'a str>,
    pub(crate) people_only: bool,
}

/// `lock` of a person's row: `None` for a team, as for an unknown account.
pub(crate) async fn lock_person(tx: &mut DbTx, account: Uuid) -> Result<Option<String>, DbError> {
    Ok(sqlx::query_scalar(LOCK_PERSON)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?)
}

pub(crate) async fn delete_with_owned_rows(tx: &mut DbTx, account: Uuid) -> Result<(), DbError> {
    for sql in DELETE_OWNED.into_iter().chain([DELETE_ACCOUNT]) {
        sqlx::query(sql)
            .bind(account)
            .execute(tx.conn())
            .await
            .map(drop)?;
    }
    Ok(())
}

/// The display name of `account`; `None` when it does not exist.
pub(crate) async fn display_name(tx: &mut DbTx, account: Uuid) -> Result<Option<String>, DbError> {
    Ok(sqlx::query_scalar::<_, String>(DISPLAY_NAME)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?)
}

/// `(provider, email, last sign-in in Unix microseconds)` of every identity of `account`, oldest first.
pub(crate) async fn identities_of(
    tx: &mut DbTx,
    account: Uuid,
) -> Result<Vec<(String, Option<String>, Option<i64>)>, DbError> {
    Ok(
        sqlx::query_as::<_, (String, Option<String>, Option<i64>)>(IDENTITIES_OF)
            .bind(account)
            .fetch_all(tx.conn())
            .await?,
    )
}

type PersonTuple = (Uuid, String, bool, Option<i64>);

fn person((id, name, active, joined_micros): PersonTuple) -> Person {
    Person {
        id,
        name,
        active,
        joined_at: joined_micros.map(Timestamp::from_unix_micros),
    }
}

/// Up to `limit` active accounts other than `caller` whose name contains `text`, in name order.
pub(crate) async fn find_people(
    tx: &mut DbTx,
    caller: Uuid,
    text: &str,
    limit: i64,
) -> Result<Vec<Person>, DbError> {
    let rows: Vec<PersonTuple> = sqlx::query_as(FIND_PEOPLE)
        .bind(caller)
        .bind(text)
        .bind(limit)
        .fetch_all(tx.conn())
        .await?;
    Ok(rows.into_iter().map(person).collect())
}

/// The identity's address becomes `email`, as the provider verified it at this sign-in; `None` removes the old one.
pub(crate) async fn keep_email(
    tx: &mut DbTx,
    identity: Uuid,
    email: Option<&str>,
) -> Result<(), DbError> {
    sqlx::query(KEEP_EMAIL)
        .bind(identity)
        .bind(email)
        .execute(tx.conn())
        .await?;
    Ok(())
}

pub(crate) async fn mail_address(tx: &mut DbTx, account: Uuid) -> Result<Option<String>, DbError> {
    Ok(sqlx::query_scalar(MAIL_ADDRESS)
        .bind(account)
        .fetch_optional(tx.conn())
        .await?)
}

pub(crate) async fn describe_people(tx: &mut DbTx, ids: &[Uuid]) -> Result<Vec<Person>, DbError> {
    let rows: Vec<PersonTuple> = sqlx::query_as(DESCRIBE_PEOPLE)
        .bind(ids)
        .fetch_all(tx.conn())
        .await?;
    Ok(rows.into_iter().map(person).collect())
}
