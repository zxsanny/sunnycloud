//! Opening an item another user shares with the caller (AZ-4672, `user_shares.md`): the answers of the personal
//! routes, for what 02 finds in the share and nothing else.

use contracts::{
    DerivedBlob, DerivedError, ListingPage, LiveFile, LiveFileLookup, NodeKind, NodeView,
    RevisionView, SharedScope, TreeReaderError, UserShareError,
};
use serde_json::Value;

use super::received_support::*;
use super::support::*;
use crate::auth::support::ADMIN_TOKEN;

#[tokio::test]
async fn a_shared_item_answers_as_the_owners_own_routes_do() {
    // Arrange: the same node, page and revision for the owner's routes and for the share.
    let stack = Stack::start().await;
    stack.script.push("TreeReader::get_node", read(node()));
    stack.script.push("TreeReader::list_children", read(page()));
    stack
        .script
        .push("TreeReader::get_revision", read(revision()));
    stack.script.push(NODE_IN_SHARE, read(node()));
    stack.script.push(CHILDREN, read(page()));
    stack.script.push("TreeReader::list_folders", read(page()));
    stack.script.push(FOLDERS, read(page()));
    stack.script.push(REVISION_IN_SHARE, read(revision()));
    let tails = [
        format!("/nodes/{NODE}"),
        format!("/nodes/{NODE}/children?after=a&limit=5"),
        format!("/nodes/{NODE}/children?kind=folder&after=a&limit=5"),
        format!("/revisions/{REVISION}"),
    ];

    for tail in &tails {
        open_share(&stack);

        // Act
        let own = stack.as_member("GET", &format!("/api/v1{tail}"), "").await;
        let shared = stack.as_member("GET", &path(tail), "").await;

        // Assert
        assert_eq!((own.status, shared.status), (200, 200), "{tail}");
        assert_eq!(shared.json(), own.json(), "{tail}");
        assert_ne!(shared.json(), Value::Null, "{tail}");
    }
    assert_eq!(
        stack.log("SharedTree"),
        [
            in_share(NODE_IN_SHARE, &format!("({NODE},)")),
            in_share(CHILDREN, &format!("({NODE}, Some(\"a\"), 5)")),
            in_share(FOLDERS, &format!("({NODE}, Some(\"a\"), 5)")),
            in_share(REVISION_IN_SHARE, &format!("({REVISION},)")),
        ]
    );
    assert_eq!(stack.log(OPEN_SHARE), vec![opened(); 4]);
    stack.stop().await;
}

#[tokio::test]
async fn a_shared_web_page_is_an_attachment_and_only_the_revision_02_answered_is_opened() {
    // Arrange: an admin, who may open kept old revisions of their own files.
    let stack = Stack::start().await;
    let auth = bearer(ADMIN_TOKEN);
    let admin = [("authorization", auth.as_str())];
    let by_node = format!("/nodes/{NODE}/content");
    let by_revision = format!("/revisions/{REVISION}/content");
    stack.script.push(OPEN_REVISION, web_page());
    let own = stack
        .call("GET", &format!("/api/v1{by_node}"), &admin, "")
        .await;
    let before = stack.log("").len();
    open_share(&stack);
    open_share(&stack);
    stack.script.push(FILE, read(LiveFileLookup::Found(file())));
    stack.script.push(REVISION_IN_SHARE, read(revision()));
    stack.script.push(OPEN_REVISION, web_page());
    stack.script.push(OPEN_REVISION, web_page());

    // Act
    let shared = [
        stack.call("GET", &path(&by_node), &admin, "").await,
        stack.call("GET", &path(&by_revision), &admin, "").await,
    ];

    // Assert
    assert_eq!(own.status, 200);
    for reply in &shared {
        assert_eq!((reply.status, &reply.body), (200, &own.body));
        for header in [
            "content-type",
            "content-disposition",
            "cache-control",
            "etag",
        ] {
            assert!(reply.header(header).is_some(), "{header}");
            assert_eq!(reply.header(header), own.header(header), "{header}");
        }
        assert!(
            reply
                .header("content-disposition")
                .is_some_and(|value| value.starts_with("attachment")),
        );
    }
    assert_eq!(
        stack.order()[before..],
        [
            OPEN_SHARE,
            FILE,
            OPEN_REVISION,
            OPEN_SHARE,
            REVISION_IN_SHARE,
            OPEN_REVISION
        ]
    );
    for line in &stack.log(OPEN_REVISION)[1..] {
        let wanted = format!("{OPEN_REVISION} ({SHARE_ACCOUNT}, Revision({REVISION}), ");
        assert!(line.starts_with(&wanted), "{line}");
        assert!(line.contains("retained_ok: false"), "{line}");
    }
    stack.stop().await;
}

#[tokio::test]
async fn a_thumbnail_is_made_of_the_file_02_answered() {
    // Arrange
    let stack = Stack::start().await;
    let kinds = [
        ("thumbnail", "Thumb"),
        ("thumbnail?size=preview", "Preview"),
        ("transcode", "Transcode"),
    ];

    for (tail, kind) in kinds {
        open_share(&stack);
        stack.script.push(FILE, read(LiveFileLookup::Found(file())));
        stack.script.push(
            OPEN_DERIVED_FOR,
            Ok::<DerivedBlob, DerivedError>(derived("image/webp")),
        );
        stack.script.push(OPEN_BLOB, served(full("image/webp", 4)));

        // Act
        let reply = stack
            .as_member("GET", &path(&format!("/nodes/{NODE}/{tail}")), "")
            .await;

        // Assert
        assert_eq!(reply.status, 200, "{tail}");
        assert_eq!(reply.header("content-type"), Some("image/webp"), "{tail}");
        let to_08 = stack.log(OPEN_DERIVED_FOR);
        assert_eq!(
            to_08.last(),
            Some(&format!(
                "{OPEN_DERIVED_FOR} ({SHARE_ACCOUNT}, {:?}, {kind})",
                file()
            )),
            "{tail}"
        );
    }
    for line in stack.log(OPEN_BLOB) {
        assert!(
            line.starts_with(&format!("{OPEN_BLOB} ({SHARE_ACCOUNT}, ")),
            "{line}"
        );
    }
    stack.stop().await;
}

#[tokio::test]
async fn an_ended_share_and_an_item_outside_the_share_answer_the_same_404_and_serve_nothing() {
    // Arrange
    let stack = Stack::start().await;

    for (method, route, reach) in reads() {
        stack
            .script
            .push(OPEN_SHARE, Err::<SharedScope, _>(UserShareError::NotFound));

        // Act
        let ended = stack.as_member(method, &route, "").await;
        open_share(&stack);
        refuse(&stack, reach);
        let outside = stack.as_member(method, &route, "").await;

        // Assert
        assert_eq!(
            (ended.status, outside.status),
            (404, 404),
            "{method} {route}"
        );
        if method == "GET" {
            assert_eq!(ended.code(), "not_found", "{route}");
            assert_eq!(shape(&ended), shape(&outside), "{route}");
        }
    }
    assert_eq!(stack.log("SharedTree").len(), reads().len());
    assert_eq!(stack.log("DownloadService"), Vec::<String>::new());
    assert_eq!(stack.log("DerivedOpener"), Vec::<String>::new());
    stack.stop().await;
}

/// 02's answer for an item the share does not reach.
fn refuse(stack: &Stack, key: &'static str) {
    let script = &stack.script;
    match key {
        NODE_IN_SHARE => script.push(key, Err::<NodeView, _>(TreeReaderError::NotFound)),
        CHILDREN => script.push(key, Err::<ListingPage, _>(TreeReaderError::NotFound)),
        REVISION_IN_SHARE => script.push(key, Err::<RevisionView, _>(TreeReaderError::NotFound)),
        _ => script.push(key, read(LiveFileLookup::Gone)),
    }
}

#[tokio::test]
async fn a_shared_folder_has_no_content() {
    // Arrange
    let stack = Stack::start().await;
    let folder = LiveFile {
        kind: NodeKind::Folder,
        revision: None,
        blob_ref: None,
        vault: false,
    };
    open_share(&stack);
    stack.script.push(FILE, read(LiveFileLookup::Found(folder)));

    // Act
    let reply = stack
        .as_member("GET", &path(&format!("/nodes/{NODE}/content")), "")
        .await;

    // Assert
    assert_eq!((reply.status, reply.code().as_str()), (404, "not_found"));
    assert_eq!(stack.log("DownloadService"), Vec::<String>::new());
    stack.stop().await;
}
