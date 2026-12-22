//! Ports of 21 for computers of family members that lend disk space (AZ-4739): they keep encrypted copies and hold no
//! key and no database, so they are a kind of their own next to the data servers (ADR-019).
//!
//! Contracts: `_docs/02_document/contracts/21_data_server/storage_machines.md`.

mod lending;

pub use lending::{
    AddedStorageMachine, JoinedStorageMachine, LendingError, OwnLending, StorageLending,
    StorageMachineAuthError, StorageMachineAuthenticator, StorageMachineIdentity,
    StorageMachineState, StorageMachineView,
};
