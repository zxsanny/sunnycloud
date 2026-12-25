use contracts::{
    AccountStatus, ActivityEntry, ActivityPage, ActivityParty, AdminError, AdminUserPage,
    AdminUserView, CreatedInvite, DeletionAccepted, DeletionError, HealthItem, HealthReport,
    HealthStatus, InviteError, InviteInfo, InviteToken, Role, SignInCheck,
};
use sc_ids::TokenKind;
use serde_json::json;

use super::support::*;
use crate::auth::support::{ADMIN_ACCOUNT, ADMIN_TOKEN};

const LIST_USERS: &str = "AdminService::list_users";
const DEFAULT_QUOTA_BYTES: i64 = 107_374_182_400;
const ACTIVITY: &str = "ActivityLog::page";
const DELETE: &str = "AccountDeletionService::request_as_admin";
const UPDATE: &str = "AdminService::update_user";
const QUOTA: &str = "AdminService::set_quota";
const SECRET: &str = "inv-ShownOnce_plain";

fn invite_info() -> InviteInfo {
    InviteInfo {
        id: INVITE,
        note: "for Bob".to_owned(),
        created_at: WHEN,
        expires_at: WHEN,
        redeemed_at: None,
    }
}

async fn as_admin(
    stack: &Stack,
    method: &str,
    path: &str,
    body: &str,
) -> crate::worker::support::Reply {
    stack.with_token(ADMIN_TOKEN, method, path, body).await
}

#[tokio::test]
async fn the_user_list_acts_as_the_admin_and_pages_by_offset_and_limit() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        LIST_USERS,
        Ok::<_, AdminError>(AdminUserPage {
            items: vec![AdminUserView {
                account: TARGET,
                display_name: "Ada Lovelace".to_owned(),
                role: Role::Admin,
                state: AccountStatus::Disabled,
                last_login: Some(WHEN),
                sign_in_check: SignInCheck::Refused(WHEN),
                used: 10,
                limit: None,
            }],
            default_quota_bytes: Some(DEFAULT_QUOTA_BYTES),
            shared_free_bytes: None,
        }),
    );
    stack.script.push(
        LIST_USERS,
        Ok::<_, AdminError>(AdminUserPage {
            items: Vec::new(),
            default_quota_bytes: Some(DEFAULT_QUOTA_BYTES),
            shared_free_bytes: None,
        }),
    );

    // Act
    let listed = as_admin(&stack, "GET", "/api/v1/admin/users?offset=20&limit=5", "").await;
    let default_page = as_admin(&stack, "GET", "/api/v1/admin/users", "").await;
    let by_member = stack.as_member("GET", "/api/v1/admin/users", "").await;

    // Assert
    assert_eq!(
        listed.json(),
        json!({"items": [{
            "id": TARGET, "display_name": "Ada Lovelace", "role": "admin", "state": "disabled",
            "last_login": WHEN_TEXT, "sign_in_check": {"state": "refused", "at": WHEN_TEXT},
            "used": 10, "limit": null,
        }], "shared_free_bytes": null, "default_quota_bytes": DEFAULT_QUOTA_BYTES})
    );
    assert_eq!(default_page.status, 200);
    assert_eq!(
        default_page.json()["default_quota_bytes"],
        DEFAULT_QUOTA_BYTES
    );
    assert_eq!(
        (by_member.status, by_member.code().as_str()),
        (403, "forbidden")
    );
    assert_eq!(
        stack.log(LIST_USERS),
        [
            format!("{LIST_USERS} admin {ADMIN_ACCOUNT} offset=20 limit=5"),
            format!("{LIST_USERS} admin {ADMIN_ACCOUNT} offset=0 limit=1000"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn an_update_passes_the_target_of_the_path_and_the_role_and_state_of_the_body() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(UPDATE, Ok::<(), AdminError>(()));
    stack.script.push(UPDATE, Ok::<(), AdminError>(()));
    let path = format!("/api/v1/admin/users/{TARGET}");

    // Act
    let both = as_admin(
        &stack,
        "PATCH",
        &path,
        r#"{"role":"user","state":"disabled"}"#,
    )
    .await;
    let none = as_admin(&stack, "PATCH", &path, "{}").await;
    let bad = as_admin(&stack, "PATCH", &path, r#"{"role":"root"}"#).await;

    // Assert
    assert_eq!((both.status, none.status, bad.status), (204, 204, 400));
    assert_eq!(
        stack.log(UPDATE),
        [
            format!("{UPDATE} admin {ADMIN_ACCOUNT} {TARGET} Some(User) Some(Disabled)"),
            format!("{UPDATE} admin {ADMIN_ACCOUNT} {TARGET} None None"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn the_last_admin_is_409_and_an_unknown_user_is_404() {
    // Arrange
    let stack = Stack::start().await;
    stack
        .script
        .push(UPDATE, Err::<(), AdminError>(AdminError::LastAdmin));
    stack
        .script
        .push(UPDATE, Err::<(), AdminError>(AdminError::NotFound));
    let path = format!("/api/v1/admin/users/{TARGET}");

    // Act
    let last = as_admin(&stack, "PATCH", &path, r#"{"role":"user"}"#).await;
    let unknown = as_admin(&stack, "PATCH", &path, r#"{"state":"disabled"}"#).await;

    // Assert
    assert_eq!((last.status, last.code().as_str()), (409, "last_admin"));
    assert_eq!(
        (unknown.status, unknown.code().as_str()),
        (404, "not_found")
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_quota_is_a_whole_number_of_bytes_or_null_for_the_default() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(QUOTA, Ok::<(), AdminError>(()));
    stack.script.push(QUOTA, Ok::<(), AdminError>(()));
    stack
        .script
        .push(QUOTA, Err::<(), AdminError>(AdminError::InvalidLimit));
    let path = format!("/api/v1/admin/users/{TARGET}/quota");

    // Act
    let set = as_admin(&stack, "PUT", &path, r#"{"limit":5000}"#).await;
    let restored = as_admin(&stack, "PUT", &path, r#"{"limit":null}"#).await;
    let refused = as_admin(&stack, "PUT", &path, r#"{"limit":-1}"#).await;
    let fraction = as_admin(&stack, "PUT", &path, r#"{"limit":1.5}"#).await;
    let missing = as_admin(&stack, "PUT", &path, "{}").await;

    // Assert
    assert_eq!((set.status, restored.status), (204, 204));
    assert_eq!(refused.status, 400);
    assert_eq!((fraction.status, missing.status), (400, 400));
    assert_eq!(
        stack.log(QUOTA),
        [
            format!("{QUOTA} admin {ADMIN_ACCOUNT} {TARGET} Some(5000)"),
            format!("{QUOTA} admin {ADMIN_ACCOUNT} {TARGET} None"),
            format!("{QUOTA} admin {ADMIN_ACCOUNT} {TARGET} Some(-1)"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn the_health_report_lists_each_item_with_its_status() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "AdminService::health",
        Ok::<HealthReport, AdminError>(HealthReport {
            items: vec![
                ("database".to_owned(), HealthItem::ok()),
                (
                    "blobs".to_owned(),
                    HealthItem::new(HealthStatus::Degraded, "slow"),
                ),
            ],
        }),
    );

    // Act
    let answer = as_admin(&stack, "GET", "/api/v1/admin/health", "").await;

    // Assert
    assert_eq!(
        answer.json(),
        json!({"items": [
            {"name": "database", "status": "ok", "detail": ""},
            {"name": "blobs", "status": "degraded", "detail": "slow"},
        ]})
    );
    stack.stop().await;
}

#[tokio::test]
async fn the_invite_url_is_built_from_the_configured_origin_with_one_trailing_slash_trimmed() {
    // Arrange
    let stack = Stack::start_with(|config| {
        config.public_url = "https://drive.example.org/".to_owned();
    })
    .await;
    stack.script.push(
        "InviteService::create_invite",
        Ok::<_, InviteError>(CreatedInvite {
            token: InviteToken(token(TokenKind::Invite, SECRET)),
            expires_at: WHEN,
        }),
    );

    // Act
    let created = as_admin(
        &stack,
        "POST",
        "/api/v1/admin/invites",
        r#"{"note":"for Bob"}"#,
    )
    .await;

    // Assert
    assert_eq!(
        created.json()["url"],
        format!("https://drive.example.org/invite#{SECRET}")
    );
    stack.stop().await;
}

#[tokio::test]
async fn an_invite_shows_its_token_once_and_the_list_never_shows_one() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "InviteService::create_invite",
        Ok::<_, InviteError>(CreatedInvite {
            token: InviteToken(token(TokenKind::Invite, SECRET)),
            expires_at: WHEN,
        }),
    );
    stack.script.push(
        "InviteService::list",
        Ok::<_, InviteError>(vec![invite_info()]),
    );
    stack
        .script
        .push("InviteService::revoke", Ok::<(), InviteError>(()));

    // Act
    let created = as_admin(
        &stack,
        "POST",
        "/api/v1/admin/invites",
        r#"{"note":"for Bob"}"#,
    )
    .await;
    let listed = as_admin(&stack, "GET", "/api/v1/admin/invites", "").await;
    let revoked = as_admin(
        &stack,
        "DELETE",
        &format!("/api/v1/admin/invites/{INVITE}"),
        "",
    )
    .await;

    // Assert
    assert_eq!(
        created.json(),
        json!({
            "token": SECRET,
            "expires_at": WHEN_TEXT,
            "url": format!("https://sunnycloud.test/invite#{SECRET}"),
        })
    );
    let listing = String::from_utf8_lossy(&listed.body).into_owned();
    assert!(
        !listing.contains(SECRET) && !listing.contains("token"),
        "{listing}"
    );
    assert_eq!(
        listed.json(),
        json!({"items": [{
            "id": INVITE, "note": "for Bob", "created_at": WHEN_TEXT, "expires_at": WHEN_TEXT,
            "redeemed_at": null,
        }]})
    );
    assert_eq!(revoked.status, 204);
    assert_eq!(
        stack.log("InviteService"),
        [
            format!("InviteService::create_invite ({ADMIN_ACCOUNT}, \"for Bob\")"),
            format!("InviteService::list ({ADMIN_ACCOUNT},)"),
            format!("InviteService::revoke ({ADMIN_ACCOUNT}, {INVITE})"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn revoking_an_unknown_revoked_or_redeemed_invite_is_404() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "InviteService::revoke",
        Err::<(), InviteError>(InviteError::NotFound),
    );
    let path = format!("/api/v1/admin/invites/{INVITE}");

    // Act
    let reply = as_admin(&stack, "DELETE", &path, "").await;

    // Assert
    assert_eq!((reply.status, reply.code().as_str()), (404, "not_found"));
    stack.stop().await;
}

#[tokio::test]
async fn no_admin_route_is_open_to_a_member_a_device_or_no_credential() {
    // Arrange
    let stack = Stack::start().await;
    let routes = [
        ("GET", "/api/v1/admin/users".to_owned(), ""),
        ("PATCH", format!("/api/v1/admin/users/{TARGET}"), "{}"),
        (
            "PUT",
            format!("/api/v1/admin/users/{TARGET}/quota"),
            r#"{"limit":1}"#,
        ),
        ("GET", "/api/v1/admin/health".to_owned(), ""),
        (
            "POST",
            "/api/v1/admin/invites".to_owned(),
            r#"{"note":"x"}"#,
        ),
        ("GET", "/api/v1/admin/invites".to_owned(), ""),
        ("DELETE", format!("/api/v1/admin/invites/{INVITE}"), ""),
    ];

    // Act
    let mut statuses = Vec::new();
    for (method, path, body) in &routes {
        statuses.push((
            stack.as_member(method, path, body).await.status,
            stack.as_device(method, path, body).await.status,
            stack.anonymous(method, path, body).await.status,
        ));
    }

    // Assert
    assert!(
        statuses.iter().all(|row| *row == (403, 403, 401)),
        "{statuses:?}"
    );
    assert_eq!(stack.calls(), 0);
    stack.stop().await;
}

#[tokio::test]
async fn a_space_limit_is_set_for_the_main_server_or_a_data_server_and_listed_by_the_same_name() {
    // Arrange
    const LIMITS: &str = "AdminService::space_limits";
    const SET: &str = "AdminService::set_space_limit";
    let stack = Stack::start().await;
    let limit = |data_server, limit_bytes| contracts::SpaceLimit {
        data_server,
        limit_bytes,
    };
    let server = uuid::Uuid::from_u128(7);
    stack.script.push(
        LIMITS,
        Ok::<_, AdminError>(contracts::ServerSpace {
            limits: vec![limit(None, 5), limit(Some(server), 6)],
            main_disk_bytes: 40,
        }),
    );
    stack.script.push(SET, Ok::<(), AdminError>(()));
    stack.script.push(SET, Ok::<(), AdminError>(()));
    let main = "/api/v1/admin/space-limits/main";
    let data = format!("/api/v1/admin/space-limits/{server}");

    // Act
    let list = as_admin(&stack, "GET", "/api/v1/admin/space-limits", "").await;
    let set = as_admin(&stack, "PUT", main, r#"{"limit":5000}"#).await;
    let removed = as_admin(&stack, "PUT", &data, r#"{"limit":null}"#).await;
    let other = as_admin(
        &stack,
        "PUT",
        "/api/v1/admin/space-limits/x",
        r#"{"limit":1}"#,
    )
    .await;

    // Assert
    assert_eq!(
        list.json(),
        json!({"items": [{"server": "main", "limit": 5}, {"server": server, "limit": 6}], "main_disk_bytes": 40})
    );
    assert_eq!((set.status, removed.status, other.status), (204, 204, 400));
    assert_eq!(
        stack.log(SET),
        [
            format!("{SET} admin {ADMIN_ACCOUNT} None Some(5000)"),
            format!("{SET} admin {ADMIN_ACCOUNT} Some({server}) None"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn the_activity_log_takes_its_filters_from_the_query_and_a_wrong_one_is_a_400() {
    // Arrange
    let stack = Stack::start().await;
    let path = "/api/v1/admin/activity";
    let party = |name: Option<&str>| ActivityParty {
        id: TARGET,
        name: name.map(str::to_owned),
    };
    stack.script.push(
        ACTIVITY,
        Ok::<_, AdminError>(ActivityPage {
            items: vec![ActivityEntry {
                id: 7,
                at: WHEN,
                event: "share_created",
                by: Some(party(Some("Ada"))),
                about: Some(party(None)),
                member: None,
                codes: vec![("role".to_owned(), "editor".to_owned())],
                count: None,
                address: None,
            }],
            next: Some(7),
        }),
    );

    // Act
    let query = format!("person={TARGET}&kind=sharing&from=2026-11-07T12:00:00Z&before=9");
    let listed = as_admin(&stack, "GET", &format!("{path}?{query}"), "").await;
    let by_member = stack.as_member("GET", path, "").await;
    let mut wrong = Vec::new();
    for query in [
        "person=ada",
        "kind=files",
        "from=yesterday",
        "to=1",
        "before=x",
    ] {
        let reply = as_admin(&stack, "GET", &format!("{path}?{query}"), "").await;
        wrong.push(reply.status);
    }

    // Assert
    assert_eq!(
        listed.json(),
        json!({"items": [{
            "id": 7, "at": WHEN_TEXT, "event": "share_created",
            "by": {"id": TARGET, "name": "Ada"}, "about": {"id": TARGET, "name": null}, "member": null,
            "codes": {"role": "editor"}, "count": null, "address": null,
        }], "next": 7})
    );
    assert_eq!(by_member.status, 403);
    assert_eq!(wrong, [400; 5]);
    let calls = stack.log("ActivityLog");
    assert_eq!(calls.len(), 1, "{calls:?}");
    for part in ["Some(Sharing)", "before: Some(9)", "to: None"] {
        assert!(calls[0].contains(part), "{part}: {}", calls[0]);
    }
    stack.stop().await;
}

#[tokio::test]
async fn deleting_a_person_answers_the_deadline_and_the_refusals_of_its_owner() {
    // Arrange
    let stack = Stack::start().await;
    let path = format!("/api/v1/admin/users/{TARGET}");
    stack.script.push(
        DELETE,
        Ok::<_, DeletionError>(DeletionAccepted { deadline: WHEN }),
    );
    stack
        .script
        .push(DELETE, Err::<DeletionAccepted, _>(DeletionError::LastAdmin));

    // Act
    let accepted = as_admin(&stack, "DELETE", &path, "").await;
    let last = as_admin(&stack, "DELETE", &path, "").await;
    let by_member = stack.as_member("DELETE", &path, "").await;

    // Assert
    assert_eq!(accepted.status, 202);
    assert_eq!(accepted.json(), json!({"deadline": WHEN_TEXT}));
    assert_eq!(last.status, 409);
    assert_eq!(by_member.status, 403);
    assert_eq!(stack.log("AccountDeletionService").len(), 2);
    stack.stop().await;
}
