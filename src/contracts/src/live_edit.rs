//! `LiveEditing`: files that several people edit at once (ADR-025, contract `live_edit.md`).

use std::sync::Arc;

use async_trait::async_trait;
use uuid::Uuid;

/// Who opens a file, and through what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveCaller {
    pub account: Uuid,
    /// Names the person's device in conflict copies.
    pub label: String,
    /// The share the file is reached through; `None` for the caller's own file.
    pub share: Option<Uuid>,
}

/// What a person sends to the room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveAsk {
    /// `room_id` is the room the person's copy is from; the answer then holds only what `state_vector` lacks.
    Join {
        room_id: Option<Uuid>,
        state_vector: Vec<u8>,
    },
    /// `seq` counts up in one seat.
    Edit {
        seq: u32,
        update: Vec<u8>,
    },
    /// Opaque to the server.
    Cursor(Vec<u8>),
    Save,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveTrouble {
    NoSpace,
    /// The file does not exist any more, for anybody.
    Gone,
    /// The new file would lack something of the old one that nobody touched, so the old one stays.
    Loss,
    Other,
}

/// Why a seat ended, or was not given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveEnd {
    /// No such file for this person, the share ended, or a file in a vault.
    NotFound,
    /// No text and no file the editors read, a damaged one, or above the size limit when it was opened.
    Unreadable,
    /// The edit could make the file larger than the limit.
    TooLarge,
    /// The room or the server is full.
    Full,
    /// The person's connection does not read what the room sends.
    Slow,
    /// What was sent cannot be an edit of this text.
    Broken,
    /// The server failed. What was confirmed is kept.
    Failed,
}

/// What the room sends to a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiveTell {
    Hello {
        person: u32,
        may_edit: bool,
        room_id: Uuid,
        /// The kind of the file: 4 is a workbook, below that it is text. In text, bit 0 says that the file starts with
        /// a byte-order mark, which the shared text never holds, and bit 1 that its lines end in CRLF, of which the
        /// shared text has LF only.
        form: u8,
    },
    State(Arc<[u8]>),
    Changed(Arc<[u8]>),
    /// Every edit of this seat up to here survives a stop of the server.
    Confirmed(u32),
    /// This edit of the seat was not made; `why` starts with a word for the client.
    Refused {
        seq: u32,
        why: String,
    },
    Person {
        person: u32,
        may_edit: bool,
        name: String,
    },
    PersonLeft(u32),
    CursorOf {
        person: u32,
        cursor: Arc<[u8]>,
    },
    /// `copy`: the file had changed outside the room, and that content is kept as a conflict copy.
    Saved {
        revision_id: Uuid,
        copy: bool,
    },
    SaveFailed(SaveTrouble),
    Rights {
        may_edit: bool,
    },
    /// Nothing follows.
    End(LiveEnd),
}

/// One person's place in a room. Dropping it is leaving.
#[async_trait]
pub trait LiveSeat: Send {
    /// Safe to drop while it waits: nothing is lost.
    async fn next(&mut self) -> LiveTell;

    /// Waits while the room is behind.
    async fn ask(&mut self, ask: LiveAsk);
}

#[async_trait]
pub trait LiveEditing: Send + Sync {
    /// The first thing told is `Hello`.
    async fn enter(&self, caller: LiveCaller, node_id: Uuid) -> Result<Box<dyn LiveSeat>, LiveEnd>;

    /// Whether somebody has the file open here, or edits of it wait to be saved.
    fn in_use(&self, node_id: Uuid) -> bool;
}
