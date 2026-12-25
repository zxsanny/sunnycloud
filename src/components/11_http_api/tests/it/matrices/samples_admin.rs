//! Mode S case data of the administrators' ports and of account deletion.

use contracts::*;
use uuid::Uuid;

use super::samples::{NODE, WHEN};
use crate::harness::Script;

pub(super) fn prepare_admin(script: &Script, owner: &str) -> bool {
    match owner {
        "AccountDeletionService::request" | "AccountDeletionService::request_as_admin" => {
            script.push(
                static_key(owner),
                Ok::<_, DeletionError>(DeletionAccepted { deadline: WHEN }),
            );
        }
        "ActivityLog::page" => script.push(
            "ActivityLog::page",
            Ok::<_, AdminError>(ActivityPage {
                items: Vec::new(),
                next: None,
            }),
        ),
        "AdminService::health" => {
            script.push(
                "AdminService::health",
                Ok::<HealthReport, AdminError>(HealthReport { items: Vec::new() }),
            );
        }
        "AdminService::list_users" => script.push(
            "AdminService::list_users",
            Ok::<AdminUserPage, AdminError>(AdminUserPage {
                items: Vec::new(),
                default_quota_bytes: None,
                shared_free_bytes: Some(1 << 30),
            }),
        ),
        "AdminService::space_limits" => script.push(
            "AdminService::space_limits",
            Ok::<_, AdminError>(contracts::ServerSpace {
                limits: Vec::new(),
                main_disk_bytes: 9,
            }),
        ),
        "AdminService::update_user"
        | "AdminService::set_quota"
        | "AdminService::set_space_limit" => {
            script.push(static_key(owner), Ok::<(), AdminError>(()));
        }
        "TeamAdmin::teams" => script.push(
            "TeamAdmin::teams",
            Ok::<Vec<TeamView>, AdminError>(Vec::new()),
        ),
        "TeamAdmin::create_team" => script.push(
            "TeamAdmin::create_team",
            Ok::<_, AdminError>(TeamView {
                id: Uuid::from_u128(0x7E),
                name: "Family".to_owned(),
                folder_id: Some(NODE),
                created_at: WHEN,
                members: Vec::new(),
            }),
        ),
        "TeamAdmin::rename_team"
        | "TeamAdmin::delete_team"
        | "TeamAdmin::set_member"
        | "TeamAdmin::remove_member" => {
            script.push(static_key(owner), Ok::<(), AdminError>(()));
        }
        _ => return false,
    }
    true
}

/// The `'static` key of an owner the match above names; the script keys calls by `&'static str`.
fn static_key(owner: &str) -> &'static str {
    [
        "AccountDeletionService::request",
        "AccountDeletionService::request_as_admin",
        "TeamAdmin::rename_team",
        "TeamAdmin::delete_team",
        "TeamAdmin::set_member",
        "TeamAdmin::remove_member",
        "AdminService::set_space_limit",
        "AdminService::update_user",
        "AdminService::set_quota",
    ]
    .into_iter()
    .find(|key| *key == owner)
    .expect("only keys listed here reach static_key")
}
