//! The read routes of a data server: the sealed key bundle, the wanted list, the repair needs and the stored bytes
//! by HTTP byte range (AC of AZ-4516 items 2 and the error mapping).

use contracts::{
    ByteRange, Confirmed, CopySourceError, Holder, KeyDeliveryError, RepairNeed, RepairPage,
    SealedBundle, WantedBlob, WantedPage,
};
use serde_json::json;
use uuid::Uuid;

use super::support::{BLOB, DATA_SERVER_ID, Stack, blob_uuid, stored_bytes};

const WANTED: &str = "/api/v1/data-server/wanted-blobs";
const NEEDS: &str = "/api/v1/data-server/repair-needs";

fn stored_path() -> String {
    format!("/api/v1/data-server/stored-blobs/{BLOB}")
}

#[tokio::test]
async fn the_sealed_bundle_is_the_current_one_for_the_data_server_of_the_token_and_confirming_says_if_the_password_is_live()
 {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "KeyDelivery::sealed_bundle",
        Ok::<_, KeyDeliveryError>(SealedBundle {
            version: 4,
            sealed: vec![1, 2, 3, 4],
        }),
    );
    stack.script.push(
        "KeyDelivery::confirm",
        Ok::<_, KeyDeliveryError>(Confirmed {
            password_live: true,
        }),
    );

    // Act
    let bundle = stack
        .as_data_server("GET", "/api/v1/data-server/key-bundles/current", &[], b"")
        .await;
    let confirmed = stack
        .as_data_server(
            "PUT",
            "/api/v1/data-server/key-bundles/4/confirmation",
            &[("content-type", "application/json")],
            br#"{"key_ids":[0,1]}"#,
        )
        .await;

    // Assert
    assert_eq!(bundle.status, 200);
    assert_eq!(bundle.json(), json!({"version": 4, "sealed": "AQIDBA=="}));
    assert_eq!(confirmed.status, 200);
    assert_eq!(confirmed.json(), json!({"password_live": true}));
    assert_eq!(
        stack.log(),
        [
            format!("KeyDelivery::sealed_bundle ({DATA_SERVER_ID})"),
            format!("KeyDelivery::confirm ({DATA_SERVER_ID}, 4, [0, 1])"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_confirmation_that_is_not_a_list_of_key_ids_never_reaches_the_port() {
    // Arrange
    let stack = Stack::start().await;
    let path = "/api/v1/data-server/key-bundles/4/confirmation";
    let bad_bodies: [&[u8]; 5] = [
        b"not json",
        br#"{"key_ids":"0"}"#,
        br#"{"key_ids":[40000]}"#,
        br#"{"key_ids":[0],"extra":1}"#,
        br#"{}"#,
    ];

    // Act
    let mut statuses = Vec::new();
    for body in bad_bodies {
        statuses.push(stack.as_data_server("PUT", path, &[], body).await.status);
    }
    let version = stack
        .as_data_server(
            "PUT",
            "/api/v1/data-server/key-bundles/four/confirmation",
            &[],
            br#"{"key_ids":[0]}"#,
        )
        .await;

    // Assert
    assert_eq!(statuses, [400; 5]);
    assert_eq!(version.status, 400);
    assert!(stack.ports_untouched(), "{:?}", stack.log());
    stack.stop().await;
}

#[tokio::test]
async fn a_bundle_for_an_unknown_data_server_is_the_one_404() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "KeyDelivery::sealed_bundle",
        Err::<SealedBundle, _>(KeyDeliveryError::NotFound),
    );

    // Act
    let reply = stack
        .as_data_server("GET", "/api/v1/data-server/key-bundles/current", &[], b"")
        .await;

    // Assert
    assert_eq!(reply.status, 404);
    assert_eq!(reply.code(), "not_found");
    stack.stop().await;
}

#[tokio::test]
async fn the_wanted_list_passes_the_cursor_and_the_limit_and_answers_the_items_and_the_next_id() {
    // Arrange
    let stack = Stack::start().await;
    let (first, next) = (Uuid::from_u128(0x11), Uuid::from_u128(0x12));
    let page = WantedPage {
        items: vec![WantedBlob {
            blob_id: first,
            stored_len: 1234,
            master_key_id: 2,
            holders: vec![Holder::Main, Holder::DataServer(next)],
        }],
        next: Some(next),
    };
    stack
        .script
        .push("CopySource::wanted", Ok::<_, CopySourceError>(page));
    stack.script.push(
        "CopySource::wanted",
        Ok::<_, CopySourceError>(WantedPage {
            items: Vec::new(),
            next: None,
        }),
    );

    // Act
    let after = Uuid::from_u128(0x10);
    let one = stack
        .as_data_server("GET", &format!("{WANTED}?after={after}&limit=50"), &[], b"")
        .await;
    let two = stack.as_data_server("GET", WANTED, &[], b"").await;

    // Assert
    assert_eq!(
        one.json(),
        json!({
            "items": [{
                "blob_id": first,
                "stored_len": 1234,
                "master_key_id": 2,
                "holders": [{"kind": "main"}, {"kind": "data_server", "id": next}],
            }],
            "next": next,
        })
    );
    assert_eq!(two.json(), json!({"items": [], "next": null}));
    assert_eq!(
        stack.log(),
        [
            format!("CopySource::wanted ({DATA_SERVER_ID}, Some({after}), 50)"),
            format!("CopySource::wanted ({DATA_SERVER_ID}, None, 500)"),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_cursor_or_limit_that_is_not_a_number_or_an_id_is_400_and_never_reaches_the_port() {
    // Arrange
    let stack = Stack::start().await;

    // Act
    let after = stack
        .as_data_server("GET", &format!("{WANTED}?after=zzz"), &[], b"")
        .await;
    let limit = stack
        .as_data_server("GET", &format!("{NEEDS}?limit=many"), &[], b"")
        .await;

    // Assert
    assert_eq!((after.status, limit.status), (400, 400));
    assert!(stack.ports_untouched());
    stack.stop().await;
}

#[tokio::test]
async fn the_repair_needs_page_carries_the_blob_ids_and_key_ids_and_no_other_member() {
    // Arrange
    let stack = Stack::start().await;
    let need = Uuid::from_u128(0x21);
    stack.script.push(
        "CopySource::needs_repair",
        Ok::<_, CopySourceError>(RepairPage {
            items: vec![RepairNeed {
                blob_id: need,
                master_key_id: 1,
            }],
            next: None,
        }),
    );

    // Act
    let reply = stack.as_data_server("GET", NEEDS, &[], b"").await;

    // Assert
    assert_eq!(
        reply.json(),
        json!({"items": [{"blob_id": need, "master_key_id": 1}], "next": null})
    );
    stack.stop().await;
}

#[tokio::test]
async fn stored_bytes_are_served_whole_as_200_and_by_one_closed_range_as_206() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "CopySource::open_stored",
        Ok::<_, CopySourceError>(stored_bytes(b"0123456789")),
    );
    stack.script.push(
        "CopySource::open_stored",
        Ok::<_, CopySourceError>(stored_bytes(b"2345")),
    );

    // Act
    let whole = stack.as_data_server("GET", &stored_path(), &[], b"").await;
    let part = stack
        .as_data_server("GET", &stored_path(), &[("range", "bytes=2-5")], b"")
        .await;

    // Assert
    assert_eq!(
        (whole.status, whole.body.as_slice()),
        (200, &b"0123456789"[..])
    );
    assert_eq!(
        whole.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(whole.header("content-range"), None);
    assert_eq!((part.status, part.body.as_slice()), (206, &b"2345"[..]));
    assert_eq!(part.header("content-range"), Some("bytes 2-5/*"));
    assert_eq!(
        stack.log(),
        [
            format!(
                "CopySource::open_stored ({DATA_SERVER_ID}, {}, None)",
                blob_uuid()
            ),
            format!(
                "CopySource::open_stored ({DATA_SERVER_ID}, {}, {:?})",
                blob_uuid(),
                Some(ByteRange { start: 2, end: 5 })
            ),
        ]
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_range_the_route_does_not_serve_is_416_before_the_port() {
    // Arrange
    let stack = Stack::start().await;
    let ranges = [
        "bytes=5-",
        "bytes=-5",
        "bytes=0-1,4-5",
        "bytes=9-3",
        "items=0-1",
        "junk",
    ];

    // Act
    let mut statuses = Vec::new();
    for range in ranges {
        let reply = stack
            .as_data_server("GET", &stored_path(), &[("range", range)], b"")
            .await;
        statuses.push((reply.status, reply.code()));
    }

    // Assert
    assert_eq!(
        statuses,
        vec![(416, "range_not_satisfiable".to_owned()); ranges.len()]
    );
    assert!(stack.ports_untouched());
    stack.stop().await;
}

#[tokio::test]
async fn a_file_that_is_not_there_is_404_and_a_range_past_its_end_is_416() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "CopySource::open_stored",
        Err::<contracts::ByteStream, _>(CopySourceError::NotAvailable),
    );
    stack.script.push(
        "CopySource::open_stored",
        Err::<contracts::ByteStream, _>(CopySourceError::RangeNotSatisfiable),
    );

    // Act
    let missing = stack.as_data_server("GET", &stored_path(), &[], b"").await;
    let past_end = stack
        .as_data_server("GET", &stored_path(), &[("range", "bytes=100-200")], b"")
        .await;

    // Assert
    assert_eq!(
        (missing.status, missing.code()),
        (404, "content_unavailable".to_owned())
    );
    assert_eq!(
        (past_end.status, past_end.code()),
        (416, "range_not_satisfiable".to_owned())
    );
    stack.stop().await;
}

#[tokio::test]
async fn a_port_failure_is_an_opaque_500_with_none_of_its_detail() {
    // Arrange
    let stack = Stack::start().await;
    stack.script.push(
        "CopySource::wanted",
        Err::<WantedPage, _>(CopySourceError::Unexpected(Box::new(
            std::io::Error::other("volume /var/lib/sunnycloud/blobs unreadable"),
        ))),
    );

    // Act
    let reply = stack.as_data_server("GET", WANTED, &[], b"").await;

    // Assert
    assert_eq!((reply.status, reply.code()), (500, "internal".to_owned()));
    let text = String::from_utf8_lossy(&reply.body).into_owned();
    assert!(!text.contains("/var/lib"), "{text}");
    stack.stop().await;
}
