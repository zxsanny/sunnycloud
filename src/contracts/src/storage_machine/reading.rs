//! Reading a file that exists only on lent computers (AZ-4748, D71). The computer opens the connection, as it opens every
//! other one; the main server then asks for pieces over it.

use async_trait::async_trait;
use bytes::Bytes;
use thiserror::Error;
use uuid::Uuid;

use crate::common::Fault;

/// The most one read may ask for.
pub const MAX_LENT_PIECE: u32 = 4 * 1024 * 1024;

/// The largest frame either side sends: one part of an answer and its head.
pub const MAX_READING_FRAME: usize = 64 * 1024 + 64;

/// The computer sent something nobody asked for; its connection is closed.
#[derive(Debug, Error, PartialEq, Eq)]
#[error("not an answer to an open request")]
pub struct ForeignFrame;

/// The main server's end of every reading connection.
pub trait LentChannels: Send + Sync {
    /// The computer's connection is open. An earlier one of the same computer ends.
    fn open(&self, machine_id: Uuid) -> Box<dyn LentChannel>;
}

/// One open connection, driven by who holds the socket. Dropping it ends every read that waits on it.
#[async_trait]
pub trait LentChannel: Send {
    /// The next frame to send; `None` when this connection must close. Loses nothing when dropped half way.
    async fn next(&mut self) -> Option<Bytes>;

    fn received(&mut self, frame: Bytes) -> Result<(), ForeignFrame>;
}

#[derive(Debug, Error)]
pub enum LentReadError {
    /// Not connected or silent: another computer may have the file.
    #[error("the computer does not answer")]
    Unreachable,
    /// The computer says it does not have these bytes, or its disk cannot read them.
    #[error("the computer does not have the bytes")]
    NotHeld,
    #[error("unexpected failure")]
    Unexpected(#[source] Fault),
}

/// Stored bytes straight from lent computers. They are what the computer says they are: whoever asks checks them.
#[async_trait]
pub trait LentReader: Send + Sync {
    /// The computers whose reading connection is open now.
    fn connected(&self) -> Vec<Uuid>;

    /// The connected computers that hold the file, the best first.
    async fn holders(&self, blob_id: Uuid) -> Result<Vec<Uuid>, LentReadError>;

    /// Exactly `len` (at most [`MAX_LENT_PIECE`]) stored bytes from `offset`.
    async fn read(
        &self,
        machine_id: Uuid,
        blob_id: Uuid,
        offset: u64,
        len: u32,
    ) -> Result<Bytes, LentReadError>;

    /// The computer's bytes were not the file's: its copy no longer counts.
    async fn wrong_copy(&self, machine_id: Uuid, blob_id: Uuid) -> Result<(), LentReadError>;
}
