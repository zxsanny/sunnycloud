//! `TeamAccounts` (ADR-022, AZ-4736): accounts nobody signs in to, made with the same lifecycle hooks as a person's
//! account, so each has its own tree, quota row and feed. 07 authorizes every call.

use contracts::{TeamAccount, TeamAccountError, TeamAccounts, async_trait};
use sc_clock::Timestamp;
use sc_db::RunError;
use sc_ids::new_id;
use thiserror::Error;
use uuid::Uuid;

use crate::accounts::IdentityAccounts;
use crate::team_repo::{self, TeamRow};

#[derive(Debug, Error)]
#[error("account lifecycle hooks are not registered")]
struct HooksNotRegistered;

fn unexpected(error: impl std::error::Error + Send + Sync + 'static) -> TeamAccountError {
    TeamAccountError::Unexpected(Box::new(error))
}

fn run_unexpected<E: std::error::Error + Send + Sync + 'static>(
    error: RunError<E>,
) -> TeamAccountError {
    match error {
        RunError::Closure(error) => unexpected(error),
        RunError::Db(error) => unexpected(error),
    }
}

fn team((id, name, created_micros): TeamRow) -> TeamAccount {
    TeamAccount {
        id,
        name,
        created_at: Timestamp::from_unix_micros(created_micros),
    }
}

#[async_trait]
impl TeamAccounts for IdentityAccounts {
    async fn create(&self, name: &str) -> Result<Uuid, TeamAccountError> {
        let hooks = self
            .hooks
            .get()
            .ok_or_else(|| unexpected(HooksNotRegistered))?;
        let id = new_id(self.clock.as_ref());
        team_repo::create(&self.db, (id, name, self.clock.now_utc()), hooks)
            .await
            .map_err(run_unexpected)?;
        Ok(id)
    }

    async fn list(&self) -> Result<Vec<TeamAccount>, TeamAccountError> {
        let rows = team_repo::list_teams(&self.db)
            .await
            .map_err(run_unexpected)?;
        Ok(rows.into_iter().map(team).collect())
    }

    async fn get(&self, id: Uuid) -> Result<TeamAccount, TeamAccountError> {
        team_repo::get_team(&self.db, id)
            .await
            .map_err(run_unexpected)?
            .map(team)
            .ok_or(TeamAccountError::NotFound)
    }

    async fn rename(&self, id: Uuid, name: &str) -> Result<(), TeamAccountError> {
        let renamed = team_repo::rename_team(&self.db, id, name)
            .await
            .map_err(run_unexpected)?;
        if renamed {
            Ok(())
        } else {
            Err(TeamAccountError::NotFound)
        }
    }
}
