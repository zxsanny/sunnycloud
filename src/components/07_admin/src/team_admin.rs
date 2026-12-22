//! `TeamAdmin` (ADR-022, AZ-4736): a team is an account of kind `team` (01) whose one folder (02) is shared with its
//! people (06). This module only combines those ports; access to the files is checked by in-place sharing alone.

use std::sync::Arc;

use contracts::{
    Actor, AdminError, NodeKind, NodeState, ShareRole, TeamAccountError, TeamAccounts, TeamAdmin,
    TeamView, TreeReader, TreeReaderError, TreeService, TreeServiceError, UserShareError,
    UserShareService, async_trait,
};
use sc_audit::{AuditEvent, AuditWriter};
use sc_observability::log_error;
use uuid::Uuid;

use crate::actor::authorize;
use crate::deletion_service::AccountDeletionServiceImpl;
use crate::user_admin::admin_action;

const MAX_NAME_CHARS: usize = 100;

pub struct TeamAdminImpl {
    teams: Arc<dyn TeamAccounts>,
    tree: Arc<dyn TreeReader>,
    folders: Arc<dyn TreeService>,
    shares: Arc<dyn UserShareService>,
    deletion: Arc<AccountDeletionServiceImpl>,
    audit: AuditWriter,
}

pub struct TeamAdminPorts {
    pub teams: Arc<dyn TeamAccounts>,
    pub tree: Arc<dyn TreeReader>,
    pub folders: Arc<dyn TreeService>,
    pub shares: Arc<dyn UserShareService>,
    pub deletion: Arc<AccountDeletionServiceImpl>,
    pub audit: AuditWriter,
}

impl TeamAdminImpl {
    pub fn new(ports: TeamAdminPorts) -> Self {
        let TeamAdminPorts {
            teams,
            tree,
            folders,
            shares,
            deletion,
            audit,
        } = ports;
        TeamAdminImpl {
            teams,
            tree,
            folders,
            shares,
            deletion,
            audit,
        }
    }

    /// The live folder at the top of the team's tree; a team has one, made with it.
    async fn folder_of(&self, team: Uuid) -> Result<Option<Uuid>, AdminError> {
        let root = self.tree.root_node(team).await.map_err(tree_error)?;
        let page = self
            .tree
            .list_children(team, root.id, None, 10)
            .await
            .map_err(tree_error)?;
        Ok(page
            .items
            .into_iter()
            .find(|node| node.kind == NodeKind::Folder && node.state == NodeState::Live)
            .map(|node| node.id))
    }

    async fn folder(&self, team: Uuid) -> Result<Uuid, AdminError> {
        self.teams.get(team).await.map_err(team_error)?;
        self.folder_of(team).await?.ok_or(AdminError::NotFound)
    }

    async fn view(&self, team: contracts::TeamAccount) -> Result<TeamView, AdminError> {
        let folder_id = self.folder_of(team.id).await?;
        let members = match folder_id {
            Some(folder) => self
                .shares
                .list(team.id, folder)
                .await
                .map_err(share_error)?,
            None => Vec::new(),
        };
        Ok(TeamView {
            id: team.id,
            name: team.name,
            folder_id,
            created_at: team.created_at,
            members,
        })
    }

    async fn record(&self, event: AuditEvent) -> Result<(), AdminError> {
        self.audit.record(event).await.map_err(unexpected)
    }

    /// The team made just now goes again: a team whose folder could not be made would hold nothing.
    async fn undo_create(&self, actor: &Actor, team: Uuid) {
        if self.deletion.begin(actor, team).await.is_err() {
            log_error!(
                "a team without its folder was not deleted",
                account_id = team
            );
        }
    }
}

/// Trimmed; at most 100 characters, no slash, no control character, not `.` or `..`.
pub(crate) fn team_name(name: &str) -> Result<&str, AdminError> {
    let name = name.trim();
    let valid = !name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && !name.contains(['/', '\\'])
        && !name.chars().any(char::is_control)
        && name != "."
        && name != "..";
    if valid {
        Ok(name)
    } else {
        Err(AdminError::InvalidName)
    }
}

fn unexpected(error: impl std::error::Error + Send + Sync + 'static) -> AdminError {
    AdminError::Unexpected(Box::new(error))
}

fn team_error(error: TeamAccountError) -> AdminError {
    match error {
        TeamAccountError::NotFound => AdminError::NotFound,
        other => unexpected(other),
    }
}

fn tree_error(error: TreeReaderError) -> AdminError {
    match error {
        TreeReaderError::NotFound => AdminError::NotFound,
        other => unexpected(other),
    }
}

fn folder_error(error: TreeServiceError) -> AdminError {
    match error {
        TreeServiceError::NameInvalid(_) => AdminError::InvalidName,
        TreeServiceError::NotFound => AdminError::NotFound,
        other => unexpected(other),
    }
}

fn share_error(error: UserShareError) -> AdminError {
    match error {
        UserShareError::TargetNotFound
        | UserShareError::MemberNotFound
        | UserShareError::NotFound => AdminError::NotFound,
        other => unexpected(other),
    }
}

fn member_event(actor: &Actor, team: Uuid, member: Uuid, action: &'static str) -> AuditEvent {
    let mut event = admin_action(actor, team, action);
    event.detail = event.detail.with_id("member_id", member);
    event
}

#[async_trait]
impl TeamAdmin for TeamAdminImpl {
    async fn teams(&self, actor: &Actor) -> Result<Vec<TeamView>, AdminError> {
        authorize(actor)?;
        let teams = self.teams.list().await.map_err(team_error)?;
        // One read per team: a household has a few.
        let mut views = Vec::with_capacity(teams.len());
        for team in teams {
            views.push(self.view(team).await?);
        }
        Ok(views)
    }

    async fn create_team(&self, actor: &Actor, name: &str) -> Result<TeamView, AdminError> {
        authorize(actor)?;
        let name = team_name(name)?;
        let team = self.teams.create(name).await.map_err(team_error)?;
        let made = async {
            let root = self.tree.root_node(team).await.map_err(tree_error)?;
            self.folders
                .create_folder(team, root.id, name)
                .await
                .map_err(folder_error)
        }
        .await;
        let folder = match made {
            Ok(folder) => folder,
            Err(error) => {
                self.undo_create(actor, team).await;
                return Err(error);
            }
        };
        self.record(admin_action(actor, team, "team_created"))
            .await?;
        let account = self.teams.get(team).await.map_err(team_error)?;
        Ok(TeamView {
            id: team,
            name: account.name,
            folder_id: Some(folder.id),
            created_at: account.created_at,
            members: Vec::new(),
        })
    }

    async fn rename_team(&self, actor: &Actor, team: Uuid, name: &str) -> Result<(), AdminError> {
        authorize(actor)?;
        let name = team_name(name)?;
        let folder = self.folder(team).await?;
        self.folders
            .update_node(team, folder, Some(name), None)
            .await
            .map_err(folder_error)?;
        self.teams.rename(team, name).await.map_err(team_error)?;
        self.record(admin_action(actor, team, "team_renamed")).await
    }

    async fn delete_team(&self, actor: &Actor, team: Uuid) -> Result<(), AdminError> {
        authorize(actor)?;
        self.teams.get(team).await.map_err(team_error)?;
        self.deletion
            .begin(actor, team)
            .await
            .map(drop)
            .map_err(|error| match error {
                contracts::DeletionError::NotFound => AdminError::NotFound,
                other => unexpected(other),
            })
    }

    async fn set_member(
        &self,
        actor: &Actor,
        team: Uuid,
        member: Uuid,
        role: ShareRole,
    ) -> Result<(), AdminError> {
        authorize(actor)?;
        match self.teams.get(member).await {
            Ok(_) => return Err(AdminError::NotFound),
            Err(TeamAccountError::NotFound) => {}
            Err(other) => return Err(unexpected(other)),
        }
        let folder = self.folder(team).await?;
        self.shares
            .grant(team, folder, member, role)
            .await
            .map_err(share_error)?;
        self.record(member_event(actor, team, member, "team_member_set"))
            .await
    }

    async fn remove_member(
        &self,
        actor: &Actor,
        team: Uuid,
        member: Uuid,
    ) -> Result<(), AdminError> {
        authorize(actor)?;
        let folder = self.folder(team).await?;
        self.shares
            .end(team, folder, member)
            .await
            .map_err(share_error)?;
        self.record(member_event(actor, team, member, "team_member_removed"))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_team_name_is_trimmed_and_refused_when_it_cannot_name_a_folder() {
        // Arrange
        let long = "x".repeat(MAX_NAME_CHARS + 1);
        let cases = [
            ("  Family ", Ok("Family")),
            ("", Err(())),
            ("   ", Err(())),
            ("a/b", Err(())),
            ("..", Err(())),
            ("tab\there", Err(())),
            (long.as_str(), Err(())),
        ];

        // Act
        let answers: Vec<_> = cases
            .iter()
            .map(|(name, _)| team_name(name).map_err(drop))
            .collect();

        // Assert
        let expected: Vec<_> = cases.iter().map(|(_, answer)| *answer).collect();
        assert_eq!(answers, expected);
    }
}
