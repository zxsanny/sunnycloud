//! Account erasure (AC-6, AC-7, D13, D23): an account with an owners file is marked when the replica shows its row
//! in state `deleting`, or shows no row and an `account_deleted` audit row names it (subject type `account`). An
//! audit row naming an account whose row is there and not `deleting` is ignored: the API role can insert audit rows.
//! Rows merely missing never erase anything. A marked account loses every listed copy and its waiting entries; its
//! owners file goes only once its row is gone, so a copy installed while the account was still `deleting` is
//! listed and erased by a later step. The audit rows are read through sc_audit's export, the one read of
//! `audit_log` outside migrations.

use std::collections::{BTreeMap, HashSet};

use contracts::BlobError;
use sc_audit::{AuditEventKind, AuditReader};
use sc_clock::Timestamp;
use sc_observability::log_info;
use uuid::Uuid;

use super::book::Entry;
use super::keeper::{Failure, Shared};
use super::replica_repo;
use crate::fault;

const DELETING: &str = "deleting";
const ACCOUNT_SUBJECT: &str = "account";

pub(super) struct Erased {
    /// Accounts that lost a copy or their owners file in this step.
    pub count: u64,
    /// Accounts whose row is gone: their owners files are removed once the waiting list is saved.
    pub finalized: Vec<Uuid>,
}

/// Erases the copies of every marked account; the caller saves `waiting`, then removes the finalized owners files.
pub(super) async fn erase_marked(
    shared: &Shared,
    waiting: &mut BTreeMap<Uuid, Entry>,
) -> Result<Erased, Failure> {
    let mut erased = Erased {
        count: 0,
        finalized: Vec::new(),
    };
    let accounts = shared
        .files("owners folder not read", |_, owners| owners.accounts())
        .await?;
    if accounts.is_empty() {
        return Ok(erased);
    }
    let states = replica_repo::account_states(&shared.ports.replica, &accounts)
        .await
        .map_err(|error| shared.replica_failure(error))?;
    let gone: HashSet<Uuid> = accounts
        .iter()
        .filter(|account| !states.contains_key(account))
        .copied()
        .collect();
    let audited = if gone.is_empty() {
        HashSet::new()
    } else {
        deleted_in_audit(shared, &gone).await?
    };
    for account in accounts {
        let deleting = states.get(&account).is_some_and(|state| state == DELETING);
        let finalized = audited.contains(&account);
        if !deleting && !finalized {
            continue;
        }
        let removed = erase_account(shared, account, waiting).await?;
        if finalized {
            erased.finalized.push(account);
        }
        if removed > 0 || finalized {
            erased.count += 1;
            log_info!("account copies erased", account_id = account);
        }
    }
    Ok(erased)
}

/// Removes every copy listed for `account` and drops their waiting entries; returns the copies removed.
async fn erase_account(
    shared: &Shared,
    account: Uuid,
    waiting: &mut BTreeMap<Uuid, Entry>,
) -> Result<u64, Failure> {
    let copies = shared
        .files("owners file not read", move |_, owners| {
            owners.read(account)
        })
        .await?;
    let mut removed = 0;
    for blob_id in copies.into_keys() {
        match shared.ports.stored.remove_held(blob_id).await {
            Ok(()) => removed += 1,
            Err(BlobError::BlobMissing) => {}
            Err(error) => return Err(shared.volume_failure("erased copy not removed", error)),
        }
        waiting.remove(&blob_id);
    }
    Ok(removed)
}

/// Of `gone`, the accounts an `account_deleted` audit row names.
async fn deleted_in_audit(shared: &Shared, gone: &HashSet<Uuid>) -> Result<HashSet<Uuid>, Failure> {
    let reader = AuditReader::new(shared.ports.replica.clone());
    let mut named = HashSet::new();
    let mut cursor = None;
    loop {
        let page = reader
            .export(
                Timestamp::from_unix_micros(0),
                Some(AuditEventKind::AccountDeleted),
                cursor,
            )
            .await
            .map_err(|error| {
                Failure::Hold(fault::caused(
                    "removal replica not read",
                    Some(shared.data_server_id),
                    error,
                ))
            })?;
        for row in page.rows {
            if row.subject_type.as_deref() == Some(ACCOUNT_SUBJECT)
                && let Some(account) = row.subject_id.filter(|id| gone.contains(id))
            {
                named.insert(account);
            }
        }
        match page.next {
            Some(next) => cursor = Some(next),
            None => return Ok(named),
        }
    }
}
