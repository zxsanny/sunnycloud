//! `PeopleDirectory` (AZ-4669, ADR-020): the names of the server's users, for picking a person to share with. The
//! `accounts` table has no row-level security, so each read runs in the caller's own scope.

use contracts::{PeopleDirectory, PeopleError, Person, async_trait};
use sc_db::{RunError, Scope};
use uuid::Uuid;

use crate::account_repo;
use crate::accounts::IdentityAccounts;

const MAX_FOUND: i64 = 20;

fn unexpected(error: impl std::error::Error + Send + Sync + 'static) -> PeopleError {
    PeopleError::Unexpected(Box::new(error))
}

#[async_trait]
impl PeopleDirectory for IdentityAccounts {
    async fn find(&self, caller: Uuid, text: &str) -> Result<Vec<Person>, PeopleError> {
        self.db
            .run(Scope::Account(caller), async |tx| {
                account_repo::find_people(tx, caller, text.trim(), MAX_FOUND).await
            })
            .await
            .map_err(|error| match error {
                RunError::Closure(error) | RunError::Db(error) => unexpected(error),
            })
    }

    async fn describe(&self, caller: Uuid, ids: &[Uuid]) -> Result<Vec<Person>, PeopleError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        self.db
            .run(Scope::Account(caller), async |tx| {
                account_repo::describe_people(tx, ids).await
            })
            .await
            .map_err(|error| match error {
                RunError::Closure(error) | RunError::Db(error) => unexpected(error),
            })
    }

    async fn mail_address(&self, account: Uuid) -> Result<Option<String>, PeopleError> {
        self.db
            .run(Scope::Account(account), async |tx| {
                account_repo::mail_address(tx, account).await
            })
            .await
            .map_err(|error| match error {
                RunError::Closure(error) | RunError::Db(error) => unexpected(error),
            })
    }
}
