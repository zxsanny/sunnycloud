//! What a room needs from the rest of the server; `store.rs` is the real one.

use async_trait::async_trait;
use contracts::{LiveCaller, LiveEnd, SaveTrouble};
use uuid::Uuid;

use crate::content::{Content, Kind};

/// What a person may do with the file now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Access {
    pub owner: Uuid,
    pub may_edit: bool,
    /// The file's current revision.
    pub revision: Uuid,
}

/// The journal of a room that did not end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Kept {
    pub room_id: Uuid,
    pub base: Uuid,
    pub form: u8,
    /// Who edited last, when something is not saved.
    pub unsaved_by: Option<LiveCaller>,
    pub updates: Vec<Vec<u8>>,
}

/// The whole state of a room, written over its journal.
pub(crate) struct Whole<'a> {
    pub room_id: Uuid,
    pub base: Uuid,
    pub form: u8,
    pub state: &'a [u8],
    /// Who edited last, when something in it is not saved.
    pub unsaved_by: Option<&'a LiveCaller>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stored {
    pub revision: Uuid,
    pub copy: bool,
}

/// The file as it is stored now.
pub(crate) struct Found {
    pub revision: Uuid,
    pub kind: Kind,
    pub content: Vec<u8>,
}

/// The journal could not be read or written. It is logged where it happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct JournalFailed;

/// One file, with its journal.
#[async_trait]
pub(crate) trait RoomFile: Send + Sync {
    async fn access(&self, caller: &LiveCaller) -> Result<Access, LiveEnd>;

    /// The content of the current revision, and that revision.
    async fn read(&self) -> Result<Found, LiveEnd>;

    /// Opens what was read, for people to edit.
    async fn open(&self, kind: Kind, content: Vec<u8>) -> Result<Box<dyn Content>, LiveEnd>;

    /// Opens what the journal has.
    async fn restore(&self, form: u8, updates: &[Vec<u8>]) -> Result<Box<dyn Content>, LiveEnd>;

    /// A new revision on top of `base`, in the name of `by`; of the owner when `None`.
    async fn save(
        &self,
        by: Option<&LiveCaller>,
        base: Uuid,
        content: Vec<u8>,
    ) -> Result<Stored, SaveTrouble>;

    async fn kept(&self) -> Result<Option<Kept>, JournalFailed>;

    /// Replaces the journal.
    async fn keep_whole(&self, whole: Whole<'_>) -> Result<(), JournalFailed>;

    /// Durable when it returns.
    async fn keep_edits(&self, by: &LiveCaller, updates: &[Vec<u8>]) -> Result<(), JournalFailed>;

    async fn forget(&self) -> Result<(), JournalFailed>;
}
