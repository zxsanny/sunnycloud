//! The `TeamAdmin` stub of `stub_services`: every call answers what `script` holds for `TeamAdmin::<method>`.

use std::sync::Arc;

use contracts::{Actor, AdminError, ShareRole, TeamAdmin, TeamView};
use uuid::Uuid;

use super::script::{Script, unscripted};

pub struct TeamStub(Script);

impl TeamStub {
    pub fn new(script: &Script) -> Arc<Self> {
        Arc::new(Self(script.clone()))
    }
}

#[contracts::async_trait]
impl TeamAdmin for TeamStub {
    async fn teams(&self, actor: &Actor) -> Result<Vec<TeamView>, AdminError> {
        let _arguments = actor;
        let key = "TeamAdmin::teams";
        self.0
            .take(key)
            .unwrap_or_else(|| Err(AdminError::Unexpected(unscripted(key))))
    }

    async fn create_team(&self, actor: &Actor, name: &str) -> Result<TeamView, AdminError> {
        let _arguments = (actor, name);
        let key = "TeamAdmin::create_team";
        self.0
            .take(key)
            .unwrap_or_else(|| Err(AdminError::Unexpected(unscripted(key))))
    }

    async fn rename_team(&self, actor: &Actor, team: Uuid, name: &str) -> Result<(), AdminError> {
        let _arguments = (actor, team, name);
        let key = "TeamAdmin::rename_team";
        self.0
            .take(key)
            .unwrap_or_else(|| Err(AdminError::Unexpected(unscripted(key))))
    }

    async fn delete_team(&self, actor: &Actor, team: Uuid) -> Result<(), AdminError> {
        let _arguments = (actor, team);
        let key = "TeamAdmin::delete_team";
        self.0
            .take(key)
            .unwrap_or_else(|| Err(AdminError::Unexpected(unscripted(key))))
    }

    async fn set_member(
        &self,
        actor: &Actor,
        team: Uuid,
        member: Uuid,
        role: ShareRole,
    ) -> Result<(), AdminError> {
        let _arguments = (actor, team, member, role);
        let key = "TeamAdmin::set_member";
        self.0
            .take(key)
            .unwrap_or_else(|| Err(AdminError::Unexpected(unscripted(key))))
    }

    async fn remove_member(
        &self,
        actor: &Actor,
        team: Uuid,
        member: Uuid,
    ) -> Result<(), AdminError> {
        let _arguments = (actor, team, member);
        let key = "TeamAdmin::remove_member";
        self.0
            .take(key)
            .unwrap_or_else(|| Err(AdminError::Unexpected(unscripted(key))))
    }
}
