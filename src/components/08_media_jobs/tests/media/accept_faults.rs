//! AZ-3847 (IT-08-10, IT-08-11 (f), IT-08-12; AC-71, AC-72): faults that land while an output or an input streams,
//! on the real 04 volume and the real queue. A lease that ends while the body streams is lost at the row
//! transaction; a body that breaks part-way and an input whose stored file is gone are storage failures. None of
//! them keeps a file, a blob row or a derived row, and none changes the job, so a retry or another worker goes on.

use bytes::Bytes;
use contracts::{AcceptOutcome, ByteStream, DerivedKind, StreamError, WorkerJobError};
use futures_util::StreamExt;
use media_shared::types::{JobKind, Lane};
use sqlx::Connection;
use sunnycloud_blobstore::blob_path;
use uuid::Uuid;

use crate::media::accept_input::{content, new_at, publish};
use crate::media::accept_support::{Accept, WORKER, meta};
use crate::media::blob_support::WEBP;
use crate::media::publish_support::tree_service;
use crate::media::queue_support::LEASE;

/// Bytes of `WEBP` sent before the second part of a two-part body.
const FIRST_PART: usize = 12;

fn label<T>(result: &Result<T, WorkerJobError>) -> &'static str {
    match result {
        Ok(_) => "Ok",
        Err(WorkerJobError::LeaseLost) => "LeaseLost",
        Err(WorkerJobError::Storage(_)) => "Storage",
        Err(WorkerJobError::Unexpected(_)) => "Unexpected",
        Err(_) => "other",
    }
}

/// `WEBP` in two parts; `second` turns the second part into what the body yields instead.
fn two_part_body(
    second: impl Fn(Bytes) -> Result<Bytes, StreamError> + Send + 'static,
) -> ByteStream {
    let parts = [
        Bytes::from_static(&WEBP[..FIRST_PART]),
        Bytes::from_static(&WEBP[FIRST_PART..]),
    ];
    Box::pin(
        futures_util::stream::iter(parts.into_iter().enumerate()).map(move |(index, part)| {
            if index == 0 { Ok(part) } else { second(part) }
        }),
    )
}

fn webp_length() -> u64 {
    u64::try_from(WEBP.len()).expect("length")
}

/// The job row's status and holder.
async fn holder(a: &Accept, job: Uuid) -> (String, Option<String>) {
    let row = a.q.row(job).await;
    (row.status, row.leased_by)
}

#[tokio::test]
async fn an_output_whose_lease_ends_while_its_body_streams_is_lease_lost_and_keeps_nothing() {
    // Arrange: the holder check passes at the start; the API clock reaches the lease end between the two parts.
    let a = Accept::new().await;
    let job = a.claimed(JobKind::Poster, 60).await;
    let clock = a.q.clock.clone();
    let body = two_part_body(move |part| {
        clock.tick(LEASE);
        Ok(part)
    });

    // Act
    let result = a
        .store
        .accept_output(
            job,
            WORKER,
            DerivedKind::Thumb,
            meta("image/webp", None, None),
            body,
            webp_length(),
        )
        .await;
    let taken_over =
        a.q.queue
            .claim(Lane::Video, "w2")
            .await
            .expect("claim")
            .expect("the job is claimable again");

    // Assert
    assert_eq!(label(&result), "LeaseLost", "{result:?}");
    assert!(a.derived(60).await.is_empty(), "no derived row");
    assert!(a.blobs.files().is_empty(), "the stored file is discarded");
    assert!(a.blob_rows().await.is_empty(), "no blob row is registered");
    assert_eq!((taken_over.job_id, taken_over.attempt), (job, 2));
    a.finish().await;
}

#[tokio::test]
async fn a_body_that_breaks_part_way_is_a_storage_failure_keeps_nothing_and_the_retry_is_accepted()
{
    // Arrange: the worker's connection drops after the first part.
    let a = Accept::new().await;
    let job = a.claimed(JobKind::Poster, 61).await;
    let body = two_part_body(|_| Err(StreamError::Source("connection reset by peer".into())));

    // Act
    let broken = a
        .store
        .accept_output(
            job,
            WORKER,
            DerivedKind::Thumb,
            meta("image/webp", None, None),
            body,
            webp_length(),
        )
        .await;
    let after_break = (
        a.derived(61).await.len(),
        a.blobs.files().len(),
        a.blob_rows().await.len(),
        holder(&a, job).await,
    );
    let retry = a.post_webp(job, DerivedKind::Thumb).await;

    // Assert
    assert_eq!(label(&broken), "Storage", "{broken:?}");
    assert_eq!(
        after_break,
        (0, 0, 0, ("running".to_owned(), Some(WORKER.to_owned())))
    );
    assert_eq!(retry, AcceptOutcome::Accepted);
    assert_eq!(a.blobs.files().len(), 1);
    assert_eq!(a.q.row(job).await.status, "succeeded");
    a.finish().await;
}

#[tokio::test]
async fn an_input_whose_stored_file_is_gone_is_a_storage_failure_and_the_job_keeps_its_lease() {
    // Arrange: a photo published through the real 02 over a blob written by the real 04; its file is then lost.
    let a = Accept::new().await;
    let (service, root) = tree_service(&a.q).await;
    let (_, revision) = publish(
        &a,
        &service,
        new_at(root, "photo.jpg"),
        &content(100_000, 21),
        "image/jpeg",
    )
    .await;
    let claimed =
        a.q.queue
            .claim(Lane::Image, WORKER)
            .await
            .expect("claim")
            .expect("stills job");
    let blob_id = revision_blob(&a, revision).await;
    std::fs::remove_file(blob_path(&a.blobs.volume, blob_id)).expect("remove the stored file");

    // Act
    let result = a.store.open_input(claimed.job_id, WORKER).await;

    // Assert
    assert_eq!(label(&result), "Storage");
    assert_eq!(
        holder(&a, claimed.job_id).await,
        ("running".to_owned(), Some(WORKER.to_owned()))
    );
    drop((result, service));
    a.finish().await;
}

/// The blob of `revision`, read by the schema owner.
async fn revision_blob(a: &Accept, revision: Uuid) -> Uuid {
    let mut conn = a.q.fixture.owner_conn().await;
    let blob = sqlx::query_scalar("SELECT blob_id FROM revisions WHERE id = $1")
        .bind(revision)
        .fetch_one(&mut conn)
        .await
        .expect("the revision's blob");
    conn.close().await.expect("close owner connection");
    blob
}
