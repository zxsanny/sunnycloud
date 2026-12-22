//! Ports of 21 for computers of family members that lend disk space (AZ-4739): they keep encrypted copies and hold no
//! key and no database, so they are a kind of their own next to the data servers (ADR-019).
//!
//! Contracts: `_docs/02_document/contracts/21_data_server/storage_machines.md`.

mod copies;
mod lending;
mod reading;

pub use copies::{
    CopyAnswer, CopyQuestion, EraseStopError, LentCopies, LentCopyError, LentEraseStop, LentFile,
    LentSpace, LentWork, MAX_LENT_RANGE, MAX_LENT_REPORT,
};
pub use lending::{
    AddedStorageMachine, JoinedStorageMachine, LendingError, LentPool, LentTally, OwnLending,
    StorageLending, StorageMachineAuthError, StorageMachineAuthenticator, StorageMachineIdentity,
    StorageMachineState, StorageMachineView,
};
pub use reading::{
    ForeignFrame, LentChannel, LentChannels, LentReadError, LentReader, MAX_LENT_PIECE,
    MAX_READING_FRAME,
};
