//! Stubs of the lent computer ports (AZ-4742): the scripted token check, and recording stubs of the rest. A call nothing
//! scripted fails as `Unexpected`.

use std::sync::{Arc, Mutex, PoisonError};

use contracts::*;
use sunnycloud_http_api::StorageMachineServices;
use uuid::Uuid;

use super::script::{Script, unscripted};

pub const MACHINE_ID: Uuid = Uuid::from_u128(0x5E);
pub const MACHINE_TOKEN: &str = "sc_smt_live-token";
/// The token of a computer that was removed.
pub const REMOVED_TOKEN: &str = "sc_smt_removed-token";

/// 21's token check for the tests: one computer in service, one removed, `Forbidden` for everything else.
#[derive(Default)]
pub struct ScriptedMachineAuth {
    presented: Mutex<Vec<String>>,
}

impl ScriptedMachineAuth {
    pub fn calls(&self) -> Vec<String> {
        self.presented
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[contracts::async_trait]
impl StorageMachineAuthenticator for ScriptedMachineAuth {
    async fn authenticate(
        &self,
        bearer: &str,
    ) -> Result<StorageMachineIdentity, StorageMachineAuthError> {
        self.presented
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(bearer.to_owned());
        match bearer {
            MACHINE_TOKEN | REMOVED_TOKEN => Ok(StorageMachineIdentity {
                id: MACHINE_ID,
                removed: bearer == REMOVED_TOKEN,
            }),
            _ => Err(StorageMachineAuthError::Forbidden),
        }
    }
}

pub fn storage_machine_services(
    script: &Script,
    authenticator: Arc<ScriptedMachineAuth>,
) -> StorageMachineServices {
    StorageMachineServices {
        authenticator,
        lending: LentStub::new(script),
        copies: LentStub::new(script),
        erase_stop: LentStub::new(script),
        channels: LentStub::new(script),
        repair_intake: LentStub::new(script),
    }
}

pub struct LentStub(Script);

impl LentStub {
    pub fn new(script: &Script) -> Arc<Self> {
        Arc::new(LentStub(script.clone()))
    }

    fn next<T: 'static, E: 'static>(
        &self,
        key: &'static str,
        arguments: String,
        unexpected: impl FnOnce(Fault) -> E,
    ) -> Result<T, E> {
        self.0.record(format!("{key} ({arguments})"));
        self.0
            .take::<Result<T, E>>(key)
            .unwrap_or_else(|| Err(unexpected(unscripted(key))))
    }
}

/// Asks for one piece, then waits; what comes back is on record.
struct StubChannel {
    script: Script,
    asked: bool,
}

pub const PIECE_REQUEST: &[u8] = b"a request";

impl LentChannels for LentStub {
    fn open(&self, machine_id: Uuid) -> Box<dyn LentChannel> {
        self.0.record(format!("LentChannels::open ({machine_id})"));
        Box::new(StubChannel {
            script: self.0.clone(),
            asked: false,
        })
    }
}

#[contracts::async_trait]
impl LentChannel for StubChannel {
    async fn next(&mut self) -> Option<axum::body::Bytes> {
        if std::mem::replace(&mut self.asked, true) {
            std::future::pending::<()>().await;
        }
        Some(axum::body::Bytes::from_static(PIECE_REQUEST))
    }

    fn received(&mut self, frame: axum::body::Bytes) -> Result<(), ForeignFrame> {
        self.script
            .record(format!("LentChannel::received ({} bytes)", frame.len()));
        if frame.starts_with(b"foreign") {
            return Err(ForeignFrame);
        }
        Ok(())
    }
}

#[contracts::async_trait]
impl RepairIntake for LentStub {
    async fn offer_piece(
        &self,
        sender_id: Uuid,
        blob_id: Uuid,
        stored_len: u64,
        offset: u64,
        _: ByteStream,
    ) -> Result<PieceOutcome, RepairIntakeError> {
        let arguments = format!("{sender_id}, {blob_id}, {stored_len}, {offset}");
        self.next(
            "RepairIntake::offer_piece",
            arguments,
            RepairIntakeError::Unexpected,
        )
    }
}

#[contracts::async_trait]
impl StorageLending for LentStub {
    async fn add(
        &self,
        person: &Principal,
        name: &str,
    ) -> Result<AddedStorageMachine, LendingError> {
        let arguments = format!("{}, {name:?}", person.account_id);
        self.next("StorageLending::add", arguments, LendingError::Unexpected)
    }

    async fn join(&self, join_code: &str) -> Result<JoinedStorageMachine, LendingError> {
        self.next(
            "StorageLending::join",
            join_code.to_owned(),
            LendingError::Unexpected,
        )
    }

    fn note_refused_join(&self) {
        self.0
            .record("StorageLending::note_refused_join".to_owned());
    }

    async fn own(&self, person: &Principal) -> Result<OwnLending, LendingError> {
        self.next(
            "StorageLending::own",
            person.account_id.to_string(),
            LendingError::Unexpected,
        )
    }

    async fn remove_own(&self, person: &Principal, machine_id: Uuid) -> Result<(), LendingError> {
        let arguments = format!("{}, {machine_id}", person.account_id);
        self.next(
            "StorageLending::remove_own",
            arguments,
            LendingError::Unexpected,
        )
    }

    async fn all(&self, _: &Actor) -> Result<Vec<StorageMachineView>, LendingError> {
        self.next(
            "StorageLending::all",
            String::new(),
            LendingError::Unexpected,
        )
    }

    async fn pool(&self, _: &Actor) -> Result<LentPool, LendingError> {
        self.next(
            "StorageLending::pool",
            String::new(),
            LendingError::Unexpected,
        )
    }

    async fn remove(&self, _: &Actor, machine_id: Uuid) -> Result<(), LendingError> {
        self.next(
            "StorageLending::remove",
            machine_id.to_string(),
            LendingError::Unexpected,
        )
    }

    async fn allowed(&self, _: &Actor) -> Result<Vec<Uuid>, LendingError> {
        self.next(
            "StorageLending::allowed",
            String::new(),
            LendingError::Unexpected,
        )
    }

    async fn allow(&self, _: &Actor, account: Uuid, may_lend: bool) -> Result<(), LendingError> {
        let arguments = format!("{account}, {may_lend}");
        self.next("StorageLending::allow", arguments, LendingError::Unexpected)
    }
}

#[contracts::async_trait]
impl LentCopies for LentStub {
    async fn work(
        &self,
        machine: StorageMachineIdentity,
        space: LentSpace,
    ) -> Result<LentWork, LentCopyError> {
        let arguments = format!("{}, {}, {space:?}", machine.id, machine.removed);
        self.next("LentCopies::work", arguments, LentCopyError::Unexpected)
    }

    async fn open(
        &self,
        machine_id: Uuid,
        blob_id: Uuid,
        range: ByteRange,
    ) -> Result<ByteStream, LentCopyError> {
        let arguments = format!("{machine_id}, {blob_id}, {}-{}", range.start, range.end);
        self.next("LentCopies::open", arguments, LentCopyError::Unexpected)
    }

    async fn held(&self, machine_id: Uuid, files: &[LentFile]) -> Result<(), LentCopyError> {
        let arguments = format!("{machine_id}, {files:?}");
        self.next("LentCopies::held", arguments, LentCopyError::Unexpected)
    }

    async fn lost(&self, machine_id: Uuid, blob_ids: &[Uuid]) -> Result<(), LentCopyError> {
        let arguments = format!("{machine_id}, {blob_ids:?}");
        self.next("LentCopies::lost", arguments, LentCopyError::Unexpected)
    }

    async fn answer(&self, machine_id: Uuid, answers: &[CopyAnswer]) -> Result<(), LentCopyError> {
        let arguments = format!("{machine_id}, {} answers", answers.len());
        self.next("LentCopies::answer", arguments, LentCopyError::Unexpected)
    }

    async fn erased(&self, machine_id: Uuid, blob_ids: &[Uuid]) -> Result<(), LentCopyError> {
        let arguments = format!("{machine_id}, {blob_ids:?}");
        self.next("LentCopies::erased", arguments, LentCopyError::Unexpected)
    }

    async fn erased_everything(
        &self,
        machine: StorageMachineIdentity,
    ) -> Result<(), LentCopyError> {
        let arguments = format!("{}, {}", machine.id, machine.removed);
        self.next(
            "LentCopies::erased_everything",
            arguments,
            LentCopyError::Unexpected,
        )
    }
}

#[contracts::async_trait]
impl LentEraseStop for LentStub {
    async fn stopped_at(&self, _: &Actor) -> Result<Option<sc_clock::Timestamp>, EraseStopError> {
        self.next(
            "LentEraseStop::stopped_at",
            String::new(),
            EraseStopError::Unexpected,
        )
    }

    async fn release(&self, _: &Actor) -> Result<(), EraseStopError> {
        self.next(
            "LentEraseStop::release",
            String::new(),
            EraseStopError::Unexpected,
        )
    }
}
