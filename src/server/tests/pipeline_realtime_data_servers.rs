//! RT-19 of `realtime.md` (AZ-4554, AC-1, AC-4, AC-5) through the real `sunnycloud serve` binary on PostgreSQL 18:
//! an admin's socket that watches the data servers gets the row of a server added on the admin route, a user's
//! socket gets none and stays open, and a demoted admin's socket is closed 4401 while their device token keeps
//! working. The diff, the timed look, a failed look and the frame bytes are `11_http_api`'s `it realtime` tests.

use crate::pipeline_support;
use crate::realtime_support;
use crate::serve_support;

use std::time::{Duration, Instant};

use pipeline_support::Pipeline;
use pipeline_support::feed::split;
use realtime_support::{Frame, Socket};
use serde_json::json;
use serve_support::http::{Response, call};
use sqlx::Connection;
use uuid::Uuid;

const WATCH: [u8; 2] = [0x60, 1];
/// The session cache (`session_cache_ttl`) may answer with the old role for a moment after a change by SQL.
const BOUND: Duration = Duration::from_secs(60);

fn json_type() -> [(&'static str, String); 1] {
    [("Content-Type", "application/json".to_owned())]
}

async fn make_admin(pipeline: &Pipeline, account: Uuid) {
    let mut admin = pipeline.stack.root.db.admin().await;
    sqlx::query("UPDATE accounts SET role = 'admin' WHERE id = $1")
        .bind(account)
        .execute(&mut admin)
        .await
        .expect("promote the account");
    admin.close().await.expect("close admin connection");
}

/// `method path` with the session `token`, again until the answer is a success (the role may still be cached).
async fn as_admin(
    pipeline: &Pipeline,
    token: &str,
    method: &str,
    path: &str,
    body: &[u8],
) -> Response {
    let mut answer = None;
    pipeline
        .poll(
            &format!("{method} {path} was not accepted"),
            Instant::now() + BOUND,
            async || {
                let got = call(
                    pipeline.stack.ports.public,
                    method,
                    path,
                    token,
                    &json_type(),
                    body,
                );
                let ok = (200..300).contains(&got.status);
                if ok {
                    answer = Some(got);
                }
                ok
            },
        )
        .await;
    answer.expect("answered")
}

#[tokio::test(flavor = "multi_thread")]
async fn rt19_an_admins_watch_gets_the_row_a_user_gets_none_and_a_demoted_admin_is_signed_out() {
    // Arrange: two admins, a user and one data server waiting for its join.
    let pipeline = Pipeline::start(&[]).await;
    pipeline.make_admin().await;
    let other_admin = pipeline.stack.account().await;
    make_admin(&pipeline, other_admin.id).await;
    let user = pipeline.stack.account().await;
    let token = &pipeline.account.token;
    let body = json!({ "name": "rt19" }).to_string();
    let added = as_admin(
        &pipeline,
        token,
        "POST",
        "/api/v1/admin/data-servers",
        body.as_bytes(),
    )
    .await
    .json();
    let server = Uuid::parse_str(added["id"].as_str().expect("id")).expect("uuid");
    let addr = pipeline.stack.ports.public;
    let (epoch, seq) = split(&pipeline.feed_cursor());
    let mut watching = Socket::subscribed(addr, token, epoch, seq).await;
    let mut not_admin = Socket::web(addr, &user.token).await;
    assert!(matches!(not_admin.frame().await, Frame::Hello { .. }));

    // Act
    watching.send(&WATCH).await;
    let row = watching.frame().await;
    not_admin.send(&WATCH).await;
    not_admin.send(&[0x02, 9, 0, 0, 0]).await;
    let answer = not_admin.frame().await;
    let demote = json!({ "role": "user" }).to_string();
    let path = format!("/api/v1/admin/users/{}", pipeline.account.id);
    as_admin(
        &pipeline,
        &other_admin.token,
        "PATCH",
        &path,
        demote.as_bytes(),
    )
    .await;
    let demoted_at = Instant::now();
    let code = watching.close_code().await;
    let closed_after = demoted_at.elapsed();
    let device = pipeline.call("GET", "/api/v1/changes/head", &[], &[]);

    // Assert
    assert_eq!(
        row,
        Frame::DataServerRow {
            id: server,
            state: 1,
            name: "rt19".to_owned(),
            last_contact_at: None
        }
    );
    assert_eq!(
        answer,
        Frame::Pong { nonce: 9 },
        "no row before the user's pong"
    );
    assert_eq!(code, Some(4401));
    assert!(
        closed_after < Duration::from_secs(7),
        "closed after {closed_after:?}"
    );
    assert_eq!(
        device.status, 200,
        "the device token keeps working: {device:?}"
    );
    pipeline.finish().await;
}
