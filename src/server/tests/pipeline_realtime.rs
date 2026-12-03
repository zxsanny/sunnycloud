//! `GET /api/v1/realtime` (`realtime.md`) through the real `sunnycloud serve` binary on PostgreSQL 18: live and
//! resumed `Change` frames of real commits, two sockets of one account and the preview frames of the real queue
//! and store. The Origin rule, the caps, the resets, revocation, malformed input, SIGTERM, the timing limits and
//! the owner-only preview push are `11_http_api`'s `it realtime` tests.

mod pipeline_support;
mod realtime_support;
mod root_support;
mod serve_support;

use std::time::Duration;

use pipeline_support::feed::{Page, split};
use pipeline_support::media::{WORKER_TOKEN, jpeg_bytes, post_output};
use pipeline_support::{File, Pipeline, entries, uuid_of};
use realtime_support::{Frame, Socket};
use uuid::Uuid;

/// A socket of the pipeline's account, subscribed at its feed head.
async fn live(pipeline: &Pipeline) -> Socket {
    let (epoch, seq) = split(&pipeline.feed_cursor());
    Socket::subscribed(
        pipeline.stack.ports.public,
        &pipeline.account.token,
        epoch,
        seq,
    )
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn rt01_a_commit_arrives_as_a_change_frame_equal_to_the_node_and_to_the_changes_item() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("rt01");
    let before = pipeline.feed_cursor();
    let mut socket = live(&pipeline).await;

    // Act
    let (node, revision) = pipeline.publish_small(folder, &File::new("one.txt", 5000, 1), None);
    let changes = socket.changes_until_end().await;
    let page = Page::of(&pipeline.changes(&pipeline.device, &before, None, None));

    // Assert
    let change = changes.last().expect("a change");
    let item = page
        .items
        .iter()
        .find(|item| item["node_id"] == node.to_string())
        .expect("the item");
    let json = pipeline.node(node);
    assert_eq!(change.node_id, node);
    assert_eq!(change.revision_id, Some(revision));
    assert_eq!((change.name.as_str(), change.size), ("one.txt", Some(5000)));
    assert_eq!(change.parent_id, Some(folder));
    assert!(!change.folder && !change.deleted && change.end);
    assert_eq!(change.size, json["size"].as_u64());
    assert_eq!(change.media_type.as_deref(), json["media_type"].as_str());
    assert_eq!(change.seq, item["seq"].as_u64().expect("seq"));
    assert_eq!(
        change.content_hash.as_deref(),
        item["content_hash"].as_str()
    );
    assert_eq!(change.name, item["name"].as_str().expect("name"));
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rt02_a_resumed_socket_gets_the_missed_commits_in_order_and_nothing_older() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("rt02");
    let mut first = live(&pipeline).await;
    pipeline.publish_small(folder, &File::new("a.txt", 100, 1), None);
    let seen = first.changes_until_end().await;
    let resume = seen.last().expect("a change");
    let (epoch, seq) = (resume.epoch, resume.seq);
    drop(first);
    pipeline.publish_small(folder, &File::new("b.txt", 100, 2), None);
    pipeline.publish_small(folder, &File::new("c.txt", 100, 3), None);

    // Act
    let mut second = Socket::subscribed(
        pipeline.stack.ports.public,
        &pipeline.account.token,
        epoch,
        seq,
    )
    .await;
    let b = second.changes_until_end().await;
    let c = second.changes_until_end().await;

    // Assert
    let names: Vec<_> = b
        .iter()
        .chain(&c)
        .map(|change| change.name.as_str())
        .collect();
    assert_eq!(names, ["b.txt", "c.txt"]);
    assert!(b[0].seq < c[0].seq && b[0].seq > seq);
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rt03_a_batch_commit_is_one_seq_and_only_its_last_frame_ends_it() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("rt03");
    let mut socket = live(&pipeline).await;
    let files: Vec<File> = (0..3)
        .map(|i| File::new(&format!("f{i}.txt"), 50 + i, 10 + i as u64))
        .collect();
    for answer in pipeline.stage_all(&files).await {
        assert_eq!(answer.status, 200, "{answer:?}");
    }

    // Act
    let committed = pipeline.commit_batch(Uuid::new_v4(), &entries(&files, folder));
    let batch = socket.changes_until_end().await;

    // Assert
    assert_eq!(committed.status, 200, "{committed:?}");
    assert!(batch.len() >= 3, "{batch:?}");
    assert!(batch.iter().all(|change| change.seq == batch[0].seq));
    assert!(batch[..batch.len() - 1].iter().all(|change| !change.end));
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rt04_both_sockets_of_an_account_get_the_frame_and_another_account_gets_none() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("rt04");
    let mut one = live(&pipeline).await;
    let mut two = live(&pipeline).await;
    let stranger = pipeline.stack.account().await;
    let (epoch, seq) = split(&pipeline.head_as(&stranger.token));
    let mut other =
        Socket::subscribed(pipeline.stack.ports.public, &stranger.token, epoch, seq).await;

    // Act
    pipeline.publish_small(folder, &File::new("shared.txt", 10, 1), None);
    let (a, b) = (one.changes_until_end().await, two.changes_until_end().await);
    let silence = tokio::time::timeout(Duration::from_secs(1), other.next()).await;

    // Assert
    assert_eq!(a.last().expect("a").name, "shared.txt");
    assert_eq!(a, b);
    assert!(silence.is_err(), "the other account received {silence:?}");
    pipeline.finish().await;
}

/// Commits a JPEG as the device and returns the first `Change` frame that carries it.
async fn commit_jpeg(
    pipeline: &Pipeline,
    socket: &mut Socket,
    folder: Uuid,
    seed: u64,
) -> realtime_support::Change {
    let committed = pipeline.commit_as(
        &pipeline.device,
        folder,
        &format!("p{seed}.jpg"),
        &jpeg_bytes(40_000, seed),
        None,
    );
    assert_eq!(committed["status"], "committed", "{committed}");
    let node = uuid_of(&committed, "node_id");
    loop {
        let batch = socket.changes_until_end().await;
        if let Some(change) = batch.into_iter().find(|change| change.node_id == node) {
            return change;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rt13_a_preview_is_pending_in_its_change_then_ready_when_the_worker_closes_the_job() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("rt13");
    let mut socket = live(&pipeline).await;
    let change = commit_jpeg(&pipeline, &mut socket, folder, 1).await;
    let job = uuid_of(&pipeline.claim_image("w1").json(), "job_id");

    // Act
    let thumb = post_output(&pipeline, job, "thumb");
    let silence = tokio::time::timeout(Duration::from_millis(500), socket.next()).await;
    let preview = post_output(&pipeline, job, "preview");
    let announced = socket.frame().await;

    // Assert
    assert_eq!((thumb, preview), (204, 204));
    assert_eq!(
        (change.thumb, change.media_type.as_deref()),
        (1, Some("image/jpeg"))
    );
    assert!(
        silence.is_err(),
        "nothing is pushed before the job closes: {silence:?}"
    );
    let hash = change.content_hash.expect("a content hash");
    assert_eq!(
        announced,
        Frame::ThumbState {
            content_hash: hash,
            state: 2
        }
    );
    pipeline.finish().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn rt13b_a_job_the_worker_fails_for_good_is_pushed_as_failed() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("rt13b");
    let mut socket = live(&pipeline).await;
    let change = commit_jpeg(&pipeline, &mut socket, folder, 2).await;
    let job = uuid_of(&pipeline.claim_image("w1").json(), "job_id");

    // Act
    let failed = pipeline.worker_call(
        WORKER_TOKEN,
        "w1",
        "POST",
        &format!("/api/v1/worker-jobs/{job}/failure"),
        r#"{"code":"decode_failed","disposition":"permanent"}"#,
    );
    assert_eq!(failed.status, 200, "{failed:?}");
    let announced = socket.frame().await;

    // Assert
    let hash = change.content_hash.expect("a content hash");
    assert_eq!(
        announced,
        Frame::ThumbState {
            content_hash: hash,
            state: 3
        }
    );
    pipeline.finish().await;
}
