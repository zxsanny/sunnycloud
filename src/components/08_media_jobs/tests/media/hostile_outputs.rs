//! AZ-3848 AC-6 (ST-08-3, AC-25), port form: hostile worker outputs labelled `image/webp` for `thumb`. An SVG with a
//! script and an HTML page whose first 12 bytes copy a WebP header are refused by their sniffed bytes; a zero stream
//! over the cap is refused with the store reading at most the cap plus one chunk of it; a WebP followed by 1 MiB of
//! trailing data is refused over the cap and, under a cap that admits it, accepted only within the dimension bound
//! (the outcome is printed as the record of ST-08-3). A refused output keeps no file, no blob row and no derived row,
//! and leaves the job running. The wire form, with the chunked body and the head-only posts, is
//! `server/tests/pipeline_media_streams.rs`.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bytes::Bytes;
use contracts::{AcceptOutcome, ByteStream, DerivedKind, OutputMeta, WorkerJobError};
use futures_util::StreamExt;
use media_shared::types::JobKind;
use uuid::Uuid;

use crate::media::accept_support::{Accept, WORKER, meta, webp};
use crate::media::queue_support::config;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
/// H1's `thumb` cap (`tests.md`, harness H1).
const H1_CAP: u64 = 64 * KIB;
/// The chunk the hostile streams arrive in: the "one buffer" of ST-08-3.
const CHUNK: u64 = 64 * KIB;
const ZERO_STREAM: u64 = 10 * MIB;
const TRAILING: usize = 1024 * 1024;

const SVG: &[u8] = b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"320\" height=\"240\">\
<script>alert(document.domain)</script></svg>";

/// An HTML page whose first 12 bytes are a WebP file header (`RIFF`, a length, `WEBP`) and nothing more of a WebP.
fn html_as_webp() -> Vec<u8> {
    let mut bytes = b"RIFF\x00\x00\x10\x00WEBP".to_vec();
    bytes.extend_from_slice(b"<html><body><script>alert(document.domain)</script></body></html>");
    bytes
}

/// A valid 1x1 WebP followed by 1 MiB of trailing bytes.
fn webp_with_trailing_data() -> Vec<u8> {
    let mut bytes = webp();
    bytes.resize(bytes.len() + TRAILING, 0xa5);
    bytes
}

fn label(result: &Result<AcceptOutcome, WorkerJobError>) -> &'static str {
    match result {
        Ok(AcceptOutcome::Accepted) => "Accepted",
        Ok(AcceptOutcome::AlreadyPresent) => "AlreadyPresent",
        Err(WorkerJobError::OutputTooLarge) => "OutputTooLarge",
        Err(WorkerJobError::OutputTypeRejected) => "OutputTypeRejected",
        Err(WorkerJobError::OutputKindRejected) => "OutputKindRejected",
        Err(WorkerJobError::LeaseLost) => "LeaseLost",
        Err(WorkerJobError::RevisionObsolete) => "RevisionObsolete",
        Err(WorkerJobError::Storage(_)) => "Storage",
        Err(WorkerJobError::Unexpected(_)) => "Unexpected",
    }
}

/// `bytes` as a stream of `CHUNK`-sized pieces; `read` counts the bytes the store has pulled from it.
fn counted(bytes: Vec<u8>, read: Arc<AtomicU64>) -> ByteStream {
    let bytes = Bytes::from(bytes);
    let pieces: Vec<Bytes> = (0..bytes.len())
        .step_by(CHUNK as usize)
        .map(|start| bytes.slice(start..(start + CHUNK as usize).min(bytes.len())))
        .collect();
    Box::pin(futures_util::stream::iter(pieces).map(move |piece| {
        read.fetch_add(piece.len() as u64, Ordering::SeqCst);
        Ok(piece)
    }))
}

/// `len` zero bytes as `CHUNK`-sized pieces made only when pulled, so a store that stops early never makes the rest.
fn zero_stream(len: u64, read: Arc<AtomicU64>) -> ByteStream {
    let pieces = len.div_ceil(CHUNK);
    Box::pin(futures_util::stream::iter(0..pieces).map(move |index| {
        let size = CHUNK.min(len - index * CHUNK);
        read.fetch_add(size, Ordering::SeqCst);
        Ok(Bytes::from(vec![0u8; size as usize]))
    }))
}

async fn with_thumb_cap(cap: u64) -> Accept {
    let mut media = config();
    media.derived_max_thumb = cap;
    Accept::with(media, |tree| tree, |store| store.registry.clone()).await
}

fn thumb_meta() -> OutputMeta {
    meta("image/webp", Some(320), Some(240))
}

/// Posts `body` as the `thumb` of `job` with `length` declared; the answer and the bytes the store read.
async fn post(
    a: &Accept,
    job: Uuid,
    output: OutputMeta,
    body: ByteStream,
    length: u64,
    read: &AtomicU64,
) -> (&'static str, u64) {
    let answer = a
        .store
        .accept_output(job, WORKER, DerivedKind::Thumb, output, body, length)
        .await;
    (label(&answer), read.load(Ordering::SeqCst))
}

async fn assert_nothing_kept(a: &Accept, jobs: &[(Uuid, u32)]) {
    for (job, n) in jobs {
        let row = a.q.row(*job).await;
        assert_eq!(
            (row.status.as_str(), row.outcome.as_deref()),
            ("running", None),
            "the refused output changed the job"
        );
        assert!(a.derived(*n).await.is_empty(), "a derived row was kept");
    }
    assert!(
        a.blobs.files().is_empty(),
        "files kept: {:?}",
        a.blobs.files()
    );
    assert!(a.blob_rows().await.is_empty(), "blob rows kept");
}

#[tokio::test]
async fn an_svg_with_a_script_and_html_behind_a_copied_webp_header_are_refused_by_their_bytes() {
    // Arrange
    let a = with_thumb_cap(H1_CAP).await;
    let svg_job = a.claimed(JobKind::Stills, 40).await;
    let html_job = a.claimed(JobKind::Stills, 41).await;
    let html = html_as_webp();

    // Act
    let mut answers = Vec::new();
    for (job, bytes) in [(svg_job, SVG.to_vec()), (html_job, html)] {
        let read = Arc::new(AtomicU64::new(0));
        let length = bytes.len() as u64;
        let body = counted(bytes, read.clone());
        answers.push(post(&a, job, thumb_meta(), body, length, &read).await);
    }

    // Assert
    let labels: Vec<&str> = answers.iter().map(|(label, _)| *label).collect();
    assert_eq!(labels, ["OutputTypeRejected", "OutputTypeRejected"]);
    assert_nothing_kept(&a, &[(svg_job, 40), (html_job, 41)]).await;
    a.finish().await;
}

#[tokio::test]
async fn a_10_mib_zero_stream_is_refused_and_the_store_reads_at_most_the_cap_plus_one_chunk() {
    // Arrange: one post declares its 10 MiB; the other declares the cap and streams 10 MiB (a body longer than its
    // declared length, which HTTP framing turns into a next request on the wire but a stream at the port can carry).
    let a = with_thumb_cap(H1_CAP).await;
    let declared_job = a.claimed(JobKind::Stills, 42).await;
    let lying_job = a.claimed(JobKind::Stills, 43).await;

    // Act
    let declared_read = Arc::new(AtomicU64::new(0));
    let declared = post(
        &a,
        declared_job,
        thumb_meta(),
        zero_stream(ZERO_STREAM, declared_read.clone()),
        ZERO_STREAM,
        &declared_read,
    )
    .await;
    let lying_read = Arc::new(AtomicU64::new(0));
    let lying = post(
        &a,
        lying_job,
        thumb_meta(),
        zero_stream(ZERO_STREAM, lying_read.clone()),
        H1_CAP,
        &lying_read,
    )
    .await;

    // Assert
    println!(
        "ST-08-3 port: 10 MiB zero stream, declared 10 MiB: {} after {} bytes read; declared {H1_CAP} \
         (the cap): {} after {} bytes read; cap {H1_CAP}, chunk {CHUNK}",
        declared.0, declared.1, lying.0, lying.1
    );
    assert_eq!(declared, ("OutputTooLarge", 0), "refused before any byte");
    assert_eq!(lying.0, "OutputTooLarge");
    assert!(
        lying.1 <= H1_CAP + CHUNK,
        "read {} bytes, more than the cap plus one chunk",
        lying.1
    );
    assert_nothing_kept(&a, &[(declared_job, 42), (lying_job, 43)]).await;
    a.finish().await;
}

#[tokio::test]
async fn a_webp_with_1_mib_of_trailing_data_is_refused_over_the_cap_before_any_byte_is_read() {
    // Arrange
    let a = with_thumb_cap(H1_CAP).await;
    let job = a.claimed(JobKind::Stills, 44).await;
    let output = webp_with_trailing_data();
    let length = output.len() as u64;

    // Act
    let read = Arc::new(AtomicU64::new(0));
    let answer = post(
        &a,
        job,
        thumb_meta(),
        counted(output, read.clone()),
        length,
        &read,
    )
    .await;

    // Assert
    println!(
        "ST-08-3 port: WebP + 1 MiB trailing ({length} bytes) under the {H1_CAP}-byte cap: {} after {} bytes read",
        answer.0, answer.1
    );
    assert_eq!(answer, ("OutputTooLarge", 0));
    assert_nothing_kept(&a, &[(job, 44)]).await;
    a.finish().await;
}

#[tokio::test]
async fn a_webp_with_1_mib_of_trailing_data_under_a_cap_that_admits_it_is_stored_only_within_the_dimension_bound()
 {
    // Arrange: the product's default thumb cap (5 MiB) admits the 1 MiB tail; only the head is sniffed.
    let cap = config().derived_max_thumb;
    let a = with_thumb_cap(cap).await;
    let job = a.claimed(JobKind::Stills, 45).await;
    let output = webp_with_trailing_data();
    let length = output.len() as u64;

    // Act
    let oversized_read = Arc::new(AtomicU64::new(0));
    let oversized = post(
        &a,
        job,
        meta("image/webp", Some(321), Some(240)),
        counted(output.clone(), oversized_read.clone()),
        length,
        &oversized_read,
    )
    .await;
    let within_read = Arc::new(AtomicU64::new(0));
    let within = post(
        &a,
        job,
        thumb_meta(),
        counted(output, within_read.clone()),
        length,
        &within_read,
    )
    .await;

    // Assert
    let stored = a.derived(45).await;
    println!(
        "ST-08-3 port record: WebP + 1 MiB trailing ({length} bytes), cap {cap}: 321 px wide {}; 320x240 {} \
         ({} bytes read), stored {:?}",
        oversized.0, within.0, within.1, stored
    );
    assert_eq!(
        oversized,
        ("OutputTypeRejected", 0),
        "over the 320 px bound, refused unread"
    );
    assert_eq!(within, ("Accepted", length));
    assert_eq!(stored.len(), 1, "{stored:?}");
    let row = &stored[0];
    assert_eq!(
        (
            row.kind.as_str(),
            row.media_type.as_str(),
            row.size,
            row.width,
            row.height
        ),
        (
            "thumb",
            "image/webp",
            i64::try_from(length).expect("a size"),
            Some(320),
            Some(240)
        )
    );
    assert!(
        row.size <= i64::try_from(cap).expect("a cap"),
        "the cap holds"
    );
    assert_eq!(a.blobs.files().len(), 1, "one file, the accepted output");
    a.finish().await;
}
