//! AZ-3657 (E-22/p05), flow F6 through the real `sunnycloud serve` binary on PostgreSQL 18 and a blob volume over
//! HTTP: the revision metadata, full, ranged, unsatisfiable and conditional reads of a 1 GiB file (AC-1). The serving
//! rules (AC-2), a flipped byte in a stored chunk (AC-3), deleted and retained content (AC-5) and the revision route
//! and HEAD (AC-6) are proved by `security_content.rs`, `download_failures.rs` and `download_access.rs` in
//! `03_transfer` and by `content/headers.rs` in `11_http_api`.
//!
//! NOT-RUN here: AC-4 (Range and full read through Caddy with the release Caddyfile). It belongs to the Compose
//! test stack of E-31/c05; this suite runs the binary alone. AC-1 records the direct time to first byte of the
//! 1 GiB read, the streaming the Caddy leg must preserve, but makes no claim about Caddy.

mod pipeline_support;
mod root_support;
mod serve_support;

use pipeline_support::Pipeline;
use pipeline_support::download::GiantFile;
use sc_ids::rollup;

const GIB: usize = 1024 * 1024 * 1024;
const LANES: usize = 4;
const RANGE_LEN: usize = 4096;

#[tokio::test(flavor = "multi_thread")]
#[ignore = "1 GiB: runs in the release CI job `pipelines-large` (owner decision 2026-11-18)"]
async fn ac1_a_1_gib_file_reads_in_full_by_range_past_the_end_and_conditionally() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("ac1");
    let file = GiantFile::new("one-gib.bin", GIB, 21);
    let blocklist = file.blocklist();
    let upload = pipeline.start_sized(folder, &file.name, file.size);
    pipeline.put_generated(upload, &file, LANES).await;
    let (node, revision) = pipeline.commit_blocklist(upload, folder, &file.name, &blocklist);
    let content_path = format!("/api/v1/nodes/{node}/content");
    let middle = file.size / 2 - RANGE_LEN / 2;

    // Act
    let metadata = pipeline.call("GET", &format!("/api/v1/revisions/{revision}"), &[], &[]);
    let full = pipeline.fetch(&content_path, &[], false);
    let ranged = pipeline.fetch(
        &content_path,
        &[(
            "Range",
            format!("bytes={middle}-{}", middle + RANGE_LEN - 1),
        )],
        true,
    );
    let past_end = pipeline.fetch(
        &content_path,
        &[("Range", format!("bytes={}-", file.size))],
        true,
    );
    let conditional = pipeline.fetch(
        &content_path,
        &[("If-None-Match", format!("\"{}\"", full.etag()))],
        true,
    );

    // Assert
    assert_eq!(metadata.status, 200, "{metadata:?}");
    let metadata = metadata.json();
    assert_eq!(metadata["size"].as_u64(), Some(GIB as u64));
    assert_eq!(metadata["content_hash"], rollup(&blocklist).to_string());
    assert_eq!(full.status, 200);
    assert!(
        full.complete(),
        "received {} of {:?}: {:?}",
        full.received,
        full.declared,
        full.cut
    );
    assert_eq!(full.file_hash, rollup(&blocklist));
    assert_eq!(full.header("accept-ranges"), Some("bytes"));
    let first_byte = full.first_byte.expect("a first byte");
    eprintln!(
        "AC-1: 1 GiB read directly, first byte after {first_byte:?}, whole body after {:?}",
        full.total
    );
    assert!(
        first_byte * 10 < full.total,
        "the body was not streamed: {first_byte:?} of {:?}",
        full.total
    );
    assert_eq!(ranged.status, 206);
    assert!(ranged.complete(), "{:?}", ranged.cut);
    assert!(
        ranged.body == file.slice(middle, RANGE_LEN),
        "the range bytes differ"
    );
    assert_eq!(
        ranged.header("content-range"),
        Some(format!("bytes {middle}-{}/{GIB}", middle + RANGE_LEN - 1).as_str())
    );
    assert_eq!(past_end.status, 416);
    assert_eq!(conditional.status, 304);
    assert_eq!(conditional.received, 0);
    pipeline.finish().await;
}
