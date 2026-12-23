//! The conflict outcomes of `publish` (ADR-005, ADR-007): a stale base keeps the superseded revision in a conflict
//! copy beside the file, a taken name gives a new file a conflict-copy name, and a commit on a deleted file revives
//! it with its tombstoned ancestors. Every name comes from helper 06's `conflict_copy_name` (UTC from the injected
//! clock, the committing device's label); every name write runs inside the entry's savepoint, so the unique name
//! index never aborts the transaction, and a race lost on it moves on to the next free name.

use contracts::{PublishOutcome, TreeCommitError};
use sc_clock::Timestamp;
use sc_db::{DbError, DbTx};
use sc_ids::new_id;
use sc_names::{NameKey, ValidName, conflict_copy_name, name_key, validate_stored_name};
use thiserror::Error;
use uuid::Uuid;

use crate::conflict_repo::{self, Tombstoned};
use crate::publish::{Committing, EntryError, Written};
use crate::publish_file::insert_revision;
use crate::publish_repo::{self, FileRow, NewFile};
use crate::service::PgTreeService;

/// The unique index that keeps names unique per folder; on commit a hit on it means "take the next name".
const NAME_INDEX: &str = "nodes_parent_name_key";

/// Races lost on the name index (a concurrent rename or folder create took the chosen name) before an entry gives
/// up with an unexpected failure.
const MAX_LOST_RACES: u32 = 8;

#[derive(Debug, Error)]
#[error("no free conflict-copy name after {0} races lost on the name index")]
struct NameRacesLost(u32);

/// Numbers of copy names that are tried one after the other before the search takes larger steps.
const ONE_BY_ONE: u64 = 8;

#[derive(Debug, Error)]
#[error("no free number for a conflict-copy name")]
struct NoFreeNumber;

#[derive(Debug, Error)]
#[error("tree row breaks an invariant: {0}")]
struct BrokenRow(&'static str);

/// The inputs of every conflict-copy name of one call: the time, read once from the injected clock, and the label
/// of the committing device.
pub(crate) struct Naming<'a> {
    pub at: Timestamp,
    pub device_label: &'a str,
}

/// Looks for the number of a free copy name. A commit of many files with one name asks for each of them while it holds
/// the account's lock, so a folder with thousands of copies must cost few lookups: the number is doubled until a name
/// is free, and then halved back to the first free one after a taken one.
#[derive(Debug, Default)]
struct NumberSearch {
    /// The highest number below `free` that is known to be taken; 0 before the first.
    taken: u64,
    free: Option<u64>,
}

impl NumberSearch {
    /// The free number, once the one before it is known to be taken.
    fn found(&self) -> Option<u64> {
        self.free.filter(|free| *free == self.taken + 1)
    }

    /// The number to look up next. `None` when no larger number exists.
    fn next(&self) -> Option<u64> {
        match self.free {
            Some(free) => Some(self.taken + (free - self.taken) / 2),
            None if self.taken < ONE_BY_ONE => Some(self.taken + 1),
            None => self.taken.checked_mul(2),
        }
    }

    fn answer(&mut self, number: u64, taken: bool) {
        if taken {
            self.taken = number;
        } else {
            self.free = Some(number);
        }
    }
}

/// The conflict-copy names of one contested name in one folder.
struct CopyNamer<'a> {
    contested: ValidName,
    naming: &'a Naming<'a>,
    parent: Uuid,
    search: NumberSearch,
    races: u32,
}

impl<'a> CopyNamer<'a> {
    fn new(contested: &str, naming: &'a Naming<'a>, parent: Uuid) -> Result<Self, EntryError> {
        let contested =
            validate_stored_name(contested).map_err(|_| broken("a stored name is invalid"))?;
        Ok(CopyNamer {
            contested,
            naming,
            parent,
            search: NumberSearch::default(),
            races: 0,
        })
    }

    /// A conflict-copy name no live node of the folder holds, with its key.
    async fn next(
        &mut self,
        tx: &mut DbTx,
        account: Uuid,
    ) -> Result<(ValidName, NameKey), EntryError> {
        loop {
            if let Some(number) = self.search.found() {
                return Ok(self.named(number));
            }
            let number = self.search.next().ok_or_else(|| {
                EntryError::Call(TreeCommitError::Unexpected(Box::new(NoFreeNumber)))
            })?;
            let (_, key) = self.named(number);
            let taken = conflict_repo::name_taken(tx, account, self.parent, key.as_str()).await?;
            self.search.answer(number, taken);
        }
    }

    fn named(&self, number: u64) -> (ValidName, NameKey) {
        let (at, label) = (self.naming.at, self.naming.device_label);
        let name = conflict_copy_name(&self.contested, at, label, number);
        let key = name_key(&name);
        (name, key)
    }

    /// The name of the last call was taken between the lookup and the write; the next call finds it taken and goes on.
    fn lost(&mut self) -> Result<(), EntryError> {
        self.races += 1;
        if self.races > MAX_LOST_RACES {
            return Err(EntryError::Call(TreeCommitError::Unexpected(Box::new(
                NameRacesLost(MAX_LOST_RACES),
            ))));
        }
        self.search.free = None;
        Ok(())
    }
}

/// Inserts `file` under a conflict-copy name of `file.name` (the contested name; `file.name_key` is not read) in
/// its folder: `CreatedAsCopy`, and the copy node of `ConflictCopied`.
pub(crate) async fn insert_as_copy(
    tx: &mut DbTx,
    file: &NewFile<'_>,
    naming: &Naming<'_>,
) -> Result<(), EntryError> {
    let mut namer = CopyNamer::new(file.name, naming, file.parent_id)?;
    loop {
        let (name, key) = namer.next(tx, file.account).await?;
        let copy = NewFile {
            name: name.as_str(),
            name_key: key.as_str(),
            ..*file
        };
        if publish_repo::insert_file(tx, &copy).await? {
            return Ok(());
        }
        namer.lost()?;
    }
}

impl PgTreeService {
    /// `ConflictCopied`: the new revision becomes current, and the revision it supersedes moves (the same row and
    /// blob, no byte copy) to a new sibling under a conflict-copy name. Both nodes are touched.
    pub(crate) async fn keep_superseded(
        &self,
        tx: &mut DbTx,
        at: &Committing<'_>,
        node_id: Uuid,
        file: &FileRow,
        superseded: Uuid,
    ) -> Result<Written, EntryError> {
        let (account, entry, now) = (at.account, at.entry, at.now);
        let parent_id = file
            .parent_id
            .ok_or_else(|| broken("a file without a parent"))?;
        let copy_node = new_id(self.clock.as_ref());
        let template = NewFile {
            id: copy_node,
            account,
            parent_id,
            vault_id: file.vault_id,
            name: file.name.as_str(),
            name_key: "",
            revision_id: superseded,
            now,
        };
        insert_as_copy(tx, &template, at.naming).await?;
        conflict_repo::reparent_revision(tx, account, superseded, copy_node).await?;
        insert_revision(tx, at, node_id, file.vault_id.is_some()).await?;
        publish_repo::set_current(tx, account, node_id, entry.revision.revision_id, now).await?;
        Ok(Written {
            outcome: PublishOutcome::ConflictCopied { copy_node },
            node_id,
            revision_id: entry.revision.revision_id,
            counted: None,
            revived: Vec::new(),
            vault: file.vault_id.is_some(),
        })
    }

    /// Edit beats delete: the tombstoned ancestors (farthest first) and the file itself when tombstoned are
    /// revived, each with `cascade_pending` cleared, and the new revision becomes current whatever the base, with
    /// no conflict copy. A name taken meanwhile gives that node a conflict-copy name; when it is the file's own
    /// name the outcome is `CreatedAsCopy` (03 then tells the client to read the name again), otherwise `Revived`.
    pub(crate) async fn revive(
        &self,
        tx: &mut DbTx,
        at: &Committing<'_>,
        node_id: Uuid,
        file: &FileRow,
        ancestors: Vec<Tombstoned>,
    ) -> Result<Written, EntryError> {
        let (account, entry, now) = (at.account, at.entry, at.now);
        for ancestor in &ancestors {
            revive_node(tx, account, ancestor, at.naming, now).await?;
        }
        let renamed = if file.deleted {
            let parent_id = file
                .parent_id
                .ok_or_else(|| broken("a file without a parent"))?;
            let own = Tombstoned {
                id: node_id,
                parent_id,
                name: file.name.clone(),
            };
            revive_node(tx, account, &own, at.naming, now).await?
        } else {
            false
        };
        insert_revision(tx, at, node_id, file.vault_id.is_some()).await?;
        publish_repo::set_current(tx, account, node_id, entry.revision.revision_id, now).await?;
        Ok(Written {
            outcome: if renamed {
                PublishOutcome::CreatedAsCopy { node: node_id }
            } else {
                PublishOutcome::Revived
            },
            node_id,
            revision_id: entry.revision.revision_id,
            counted: file.counted().copied(),
            revived: ancestors.iter().map(|ancestor| ancestor.id).collect(),
            vault: file.vault_id.is_some(),
        })
    }
}

/// Revives one node under its own name, or under a conflict-copy name when its name is taken; `true` when renamed.
pub(crate) async fn revive_node(
    tx: &mut DbTx,
    account: Uuid,
    node: &Tombstoned,
    naming: &Naming<'_>,
    now: Timestamp,
) -> Result<bool, EntryError> {
    if try_revive(tx, account, node.id, None, now).await? {
        return Ok(false);
    }
    let mut namer = CopyNamer::new(&node.name, naming, node.parent_id)?;
    loop {
        let (name, key) = namer.next(tx, account).await?;
        let rename = Some((name.as_str(), key.as_str()));
        if try_revive(tx, account, node.id, rename, now).await? {
            return Ok(true);
        }
        namer.lost()?;
    }
}

/// An `UPDATE` cannot skip a taken name the way the insert does, so it runs in a nested savepoint: a hit on the
/// name index rolls back only that statement and answers `false`.
async fn try_revive(
    tx: &mut DbTx,
    account: Uuid,
    id: Uuid,
    rename: Option<(&str, &str)>,
    now: Timestamp,
) -> Result<bool, DbError> {
    match tx
        .savepoint(async |tx| conflict_repo::revive(tx, account, id, rename, now).await)
        .await
    {
        Ok(()) => Ok(true),
        Err(DbError::UniqueViolation {
            constraint: Some(ref constraint),
        }) if constraint == NAME_INDEX => Ok(false),
        Err(other) => Err(other),
    }
}

fn broken(what: &'static str) -> EntryError {
    EntryError::Call(TreeCommitError::Unexpected(Box::new(BrokenRow(what))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-04 09:07 UTC.
    const AT: Timestamp = Timestamp::from_unix_micros(1_793_783_220_000_000);

    fn naming() -> Naming<'static> {
        Naming {
            at: AT,
            device_label: "phone-2",
        }
    }

    /// The found number and how many lookups it took, in a folder where `taken` answers for each number.
    fn search(taken: impl Fn(u64) -> bool) -> (Option<u64>, u32) {
        let mut search = NumberSearch::default();
        let mut lookups = 0;
        while search.found().is_none() {
            let Some(number) = search.next() else {
                return (None, lookups);
            };
            search.answer(number, taken(number));
            lookups += 1;
        }
        (search.found(), lookups)
    }

    #[test]
    fn the_next_number_is_found_with_few_lookups_however_many_are_taken() {
        // Arrange
        let copies = [0, 1, 2, 7, 8, 9, 31, 32, 499, 100_000];

        // Act
        let found = copies.map(|copies| search(|number| number <= copies));

        // Assert
        assert_eq!(
            found.map(|(number, _)| number),
            copies.map(|copies| Some(copies + 1))
        );
        let lookups = found.map(|(_, lookups)| lookups);
        assert!(lookups.iter().all(|lookups| *lookups <= 40), "{lookups:?}");
    }

    #[test]
    fn a_number_with_a_gap_before_it_is_free_and_the_search_always_ends() {
        // Arrange: 9 to 15 are free, and then a folder made to keep the search going.
        let gap = |number: u64| number <= 8 || number == 16;
        let hostile = |number: u64| number <= 8 || number.is_power_of_two();

        // Act
        let (behind_the_gap, _) = search(gap);
        let (none, lookups) = search(hostile);

        // Assert
        assert_eq!(behind_the_gap, Some(17));
        assert_eq!((none, lookups), (None, 68));
    }

    #[test]
    fn races_lost_on_the_name_index_are_bounded() {
        // Arrange
        let naming = naming();
        let mut namer = CopyNamer::new("a.txt", &naming, Uuid::new_v4())
            .unwrap_or_else(|_| panic!("a valid contested name"));

        // Act
        let within: Vec<bool> = (0..MAX_LOST_RACES).map(|_| namer.lost().is_ok()).collect();
        let beyond = namer.lost();

        // Assert
        assert!(within.iter().all(|ok| *ok), "{within:?}");
        assert!(matches!(
            beyond,
            Err(EntryError::Call(TreeCommitError::Unexpected(_)))
        ));
    }
}
