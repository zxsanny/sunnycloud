//! The per-account fake of a person's own lent computers.

use contracts::*;
use uuid::Uuid;

use super::gates::Gate;
use crate::harness::storage_machines::LentStub;

#[contracts::async_trait]
impl StorageLending for Gate<LentStub> {
    async fn add(
        &self,
        person: &Principal,
        name: &str,
    ) -> Result<AddedStorageMachine, LendingError> {
        self.inner.add(person, name).await
    }

    async fn join(&self, join_code: &str) -> Result<JoinedStorageMachine, LendingError> {
        self.inner.join(join_code).await
    }

    fn note_refused_join(&self) {
        self.inner.note_refused_join();
    }

    async fn own(&self, person: &Principal) -> Result<OwnLending, LendingError> {
        self.inner.own(person).await
    }

    async fn remove_own(&self, person: &Principal, machine_id: Uuid) -> Result<(), LendingError> {
        if !self.admit(
            "StorageLending::remove_own",
            person.account_id,
            &[machine_id],
        ) {
            return Err(LendingError::NotFound);
        }
        self.inner.remove_own(person, machine_id).await
    }

    async fn all(&self, actor: &Actor) -> Result<Vec<StorageMachineView>, LendingError> {
        self.inner.all(actor).await
    }

    async fn pool(&self, actor: &Actor) -> Result<LentPool, LendingError> {
        self.inner.pool(actor).await
    }

    async fn remove(&self, actor: &Actor, machine_id: Uuid) -> Result<(), LendingError> {
        self.inner.remove(actor, machine_id).await
    }

    async fn allowed(&self, actor: &Actor) -> Result<Vec<Uuid>, LendingError> {
        self.inner.allowed(actor).await
    }

    async fn allow(
        &self,
        actor: &Actor,
        account: Uuid,
        may_lend: bool,
    ) -> Result<(), LendingError> {
        self.inner.allow(actor, account, may_lend).await
    }
}
