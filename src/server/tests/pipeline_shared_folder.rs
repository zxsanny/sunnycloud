//! Sharing with users through the real `sunnycloud serve` binary on PostgreSQL 18 (`user_shares.md`, AZ-4675 AC-1):
//! one walk from the owner's grant to the end of the share, with the member's page following the folder. Every rule of
//! access is proved by the component tests of 02, 03, 06 and 11.

use crate::pipeline_support;
use crate::realtime_support;
use crate::serve_support;

use pipeline_support::feed::split;
use pipeline_support::{File, Pipeline, entries, json_type, staged_headers, uuid_of};
use realtime_support::{Frame, Socket, open_shared};
use serde_json::json;
use serve_support::account::Account;
use serve_support::http::{Response, call};
use uuid::Uuid;

/// `method path` with the session of `account`, as its browser does it.
fn browser(
    pipeline: &Pipeline,
    account: &Account,
    method: &str,
    path: &str,
    headers: &[(&str, String)],
    body: &[u8],
) -> Response {
    let public = pipeline.stack.ports.public;
    let path = format!("/api/v1/{path}");
    call(public, method, &path, &account.token, headers, body)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_member_follows_opens_and_saves_into_a_shared_folder_until_the_owner_ends_it() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let (owner, folder) = (&pipeline.account, pipeline.folder("shared"));
    let private = pipeline.folder("private");
    let member = pipeline.stack.account().await;
    let as_member = |method: &str, path: &str| browser(&pipeline, &member, method, path, &[], &[]);
    let membership = format!("nodes/{folder}/members/{}", member.id);
    let role = json!({"role": "editor"}).to_string();

    // Act
    let granted = browser(
        &pipeline,
        owner,
        "PUT",
        &membership,
        &[json_type()],
        role.as_bytes(),
    );
    let received = as_member("GET", "received-shares").json();
    let share = uuid_of(&received["items"][0], "share_id");
    let prefix = format!("received-shares/{share}");
    let (epoch, seq) = split(&pipeline.head_as(&member.token));
    let mut page = Socket::subscribed(pipeline.stack.ports.public, &member.token, epoch, seq).await;
    page.send(&open_shared(share, folder)).await;
    let opened = page.frame().await;

    pipeline.publish_small(private, &File::new("private.txt", 10, 1), None);
    let (by_owner, revision) =
        pipeline.publish_small(folder, &File::new("by owner.txt", 5000, 2), None);
    let first = page.frame().await;
    let content = as_member("GET", &format!("{prefix}/nodes/{by_owner}/content"));

    let file = File::new("by member.txt", 70, 3);
    let staged = browser(
        &pipeline,
        &member,
        "PUT",
        &format!("{prefix}/staged-uploads/{}", file.key),
        &staged_headers(&file),
        &file.bytes,
    );
    let batch = json!({"commit_id": Uuid::new_v4(), "entries": entries(std::slice::from_ref(&file), folder)});
    let committed = browser(
        &pipeline,
        &member,
        "POST",
        &format!("{prefix}/commits:batch"),
        &[json_type()],
        batch.to_string().as_bytes(),
    );
    let second = page.frame().await;
    let outside = as_member("GET", &format!("{prefix}/nodes/{private}"));

    let ended = browser(&pipeline, owner, "DELETE", &membership, &[], &[]);
    let after = as_member("GET", &format!("{prefix}/nodes/{by_owner}"));
    let last = page.frame().await;

    // Assert
    assert_eq!(granted.status, 200, "{granted:?}");
    assert_eq!(uuid_of(&received["items"][0], "owner_id"), owner.id);
    assert_eq!(uuid_of(&received["items"][0]["item"], "node_id"), folder);
    assert_eq!(opened, Frame::SharedOpened { folder_id: folder });
    assert!(
        matches!(&first, Frame::SharedChange { folder_id, node_id, name, revision_id, size: Some(5000), .. }
            if (*folder_id, *node_id, *revision_id) == (folder, by_owner, Some(revision)) && name == "by owner.txt"),
        "{first:?}"
    );
    assert_eq!(content.body, pipeline.download(by_owner));
    assert_eq!(staged.status, 200, "{staged:?}");
    assert_eq!(committed.status, 200, "{committed:?}");
    let saved = uuid_of(&committed.json()["entries"][0], "node_id");
    assert!(
        matches!(&second, Frame::SharedChange { node_id, name, .. } if *node_id == saved && name == "by member.txt"),
        "{second:?}"
    );
    assert_eq!(pipeline.download(saved), file.bytes);
    assert_eq!(
        (outside.status, outside.code().as_str()),
        (404, "not_found")
    );
    assert_eq!(ended.status, 204, "{ended:?}");
    assert_eq!((after.status, after.code().as_str()), (404, "not_found"));
    assert_eq!(
        last,
        Frame::SharedEnded {
            folder_id: folder,
            reason: 1
        }
    );
    pipeline.finish().await;
}
