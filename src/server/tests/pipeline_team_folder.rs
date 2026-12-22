//! Teams through the real `sunnycloud serve` binary on PostgreSQL 18 (ADR-022, AZ-4736): an admin makes a team and
//! adds a person, who saves into the team's folder through in-place sharing; the person's removal ends access and the
//! file stays with the team. The sharing rules themselves are proved by `pipeline_shared_folder` and the tests of 02,
//! 03 and 06.

mod pipeline_support;
mod realtime_support;
mod root_support;
mod serve_support;

use pipeline_support::{File, Pipeline, entries, json_type, staged_headers, uuid_of};
use serde_json::{Value, json};
use serve_support::account::Account;
use serve_support::http::{Response, call};
use sqlx::Connection;
use uuid::Uuid;

fn browser(
    pipeline: &Pipeline,
    account: &Account,
    method: &str,
    path: &str,
    body: &Value,
) -> Response {
    let public = pipeline.stack.ports.public;
    let path = format!("/api/v1/{path}");
    let (headers, bytes) = match body {
        Value::Null => (Vec::new(), Vec::new()),
        body => (vec![json_type()], body.to_string().into_bytes()),
    };
    call(public, method, &path, &account.token, &headers, &bytes)
}

async fn make_admin(pipeline: &Pipeline, account: &Account) {
    let mut admin = pipeline.stack.root.db.admin().await;
    sqlx::query("UPDATE accounts SET role = 'admin' WHERE id = $1")
        .bind(account.id)
        .execute(&mut admin)
        .await
        .expect("make the account an admin");
    admin.close().await.expect("close admin connection");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_person_in_a_team_saves_into_its_folder_until_removed_and_the_file_stays_with_the_team() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let admin = pipeline.stack.account().await;
    make_admin(&pipeline, &admin).await;
    let person = pipeline.stack.account().await;
    let none = Value::Null;
    let file = File::new("holiday.txt", 70, 7);

    // Act
    let created = browser(
        &pipeline,
        &admin,
        "POST",
        "admin/teams",
        &json!({"name": " Family "}),
    );
    let team = uuid_of(&created.json(), "id");
    let folder = uuid_of(&created.json(), "folder_id");
    let membership = format!("admin/teams/{team}/members/{}", person.id);
    let added = browser(
        &pipeline,
        &admin,
        "PUT",
        &membership,
        &json!({"role": "editor"}),
    );
    let by_person = browser(
        &pipeline,
        &person,
        "PUT",
        &membership,
        &json!({"role": "editor"}),
    );
    let received = browser(&pipeline, &person, "GET", "received-shares", &none).json();
    let share = uuid_of(&received["items"][0], "share_id");
    let prefix = format!("received-shares/{share}");
    let staged = call(
        pipeline.stack.ports.public,
        "PUT",
        &format!("/api/v1/{prefix}/staged-uploads/{}", file.key),
        &person.token,
        &staged_headers(&file),
        &file.bytes,
    );
    let batch = json!({"commit_id": Uuid::new_v4(), "entries": entries(std::slice::from_ref(&file), folder)});
    let committed = browser(
        &pipeline,
        &person,
        "POST",
        &format!("{prefix}/commits:batch"),
        &batch,
    );
    let saved = uuid_of(&committed.json()["entries"][0], "node_id");
    let people = browser(&pipeline, &person, "GET", "people?name=", &none).json();
    let users = browser(&pipeline, &admin, "GET", "admin/users", &none).json();

    let removed = browser(&pipeline, &admin, "DELETE", &membership, &none);
    let after = browser(
        &pipeline,
        &person,
        "GET",
        &format!("{prefix}/nodes/{saved}"),
        &none,
    );
    browser(
        &pipeline,
        &admin,
        "PUT",
        &membership,
        &json!({"role": "viewer"}),
    );
    let again = browser(&pipeline, &person, "GET", "received-shares", &none).json();
    let share_again = uuid_of(&again["items"][0], "share_id");
    let kept = browser(
        &pipeline,
        &person,
        "GET",
        &format!("received-shares/{share_again}/nodes/{saved}"),
        &none,
    );
    let teams = browser(&pipeline, &admin, "GET", "admin/teams", &none).json();
    let deleted = browser(
        &pipeline,
        &admin,
        "DELETE",
        &format!("admin/teams/{team}"),
        &none,
    );
    let left = browser(&pipeline, &admin, "GET", "admin/teams", &none).json();

    // Assert
    assert_eq!(created.status, 201, "{created:?}");
    assert_eq!(created.json()["name"], "Family");
    assert_eq!(added.status, 204, "{added:?}");
    assert_eq!(
        by_person.status, 403,
        "only an admin sets up a team: {by_person:?}"
    );
    assert_eq!(received["items"][0]["owner_name"], "Family");
    assert_eq!(uuid_of(&received["items"][0]["item"], "node_id"), folder);
    assert_eq!(
        (staged.status, committed.status),
        (200, 200),
        "{staged:?} {committed:?}"
    );
    let ids = |list: &Value| -> Vec<String> {
        list["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|item| item["id"].to_string())
            .collect()
    };
    let team_id = format!("\"{team}\"");
    assert!(
        !ids(&people).contains(&team_id),
        "a team is no person to share with: {people}"
    );
    assert!(
        !ids(&users).contains(&team_id),
        "a team is no user: {users}"
    );
    assert_eq!(removed.status, 204, "{removed:?}");
    assert_eq!((after.status, after.code().as_str()), (404, "not_found"));
    assert_eq!(
        kept.status, 200,
        "the file stays in the team's folder: {kept:?}"
    );
    assert_eq!(kept.json()["name"], "holiday.txt");
    assert_eq!(teams["items"][0]["members"][0]["role"], "viewer");
    assert_eq!(deleted.status, 204, "{deleted:?}");
    assert_eq!(left["items"], json!([]));
}
