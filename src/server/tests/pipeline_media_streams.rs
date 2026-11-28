//! AZ-3848 (E-18/c13), harness H1, wire form: the streamed bodies of the worker routes on the internal listener of the
//! real `sunnycloud serve` binary, on PostgreSQL 18, a blob volume and the real 02, 03, 04 and 08.
//!
//! ST-08-3 (AC-25): hostile outputs to `thumb`, every one labelled `image/webp`, with the thumb cap at 2 MiB so that a
//! WebP with 1 MiB of trailing data fits and the outcome is recorded with the cap holding. An SVG with a script and
//! an HTML page behind a copied 12-byte WebP header are 422; a 10 MiB zero stream, chunked or with its length
//! declared, and a WebP over the cap are refused from the request head while the client has sent no body byte, so
//! the server has read nothing of them, and the connection is closed after the answer; a refused post stores
//! nothing. The chunked stream is 411 `length_required` (the output route needs a `Content-Length`), a declared
//! length over the cap 413 `size_too_large` from 11's body limit; the cap-plus-one-chunk bound of a stream longer
//! than its length is the port form's (`08_media_jobs/tests/media/hostile_outputs.rs`), since HTTP frames a body by
//! its length.
//!
//! PT-08-3 (AC-72): a 1 GiB DS-25-like file (dense, with an MP4 head) fetched by one worker on loopback: the input
//! hashes to the manifest block by block and the API's resident set grows by less than 64 MiB (fail at 200 MiB);
//! the rate (112 MB/s, fail below 90 MB/s) counts on REF-SRV only. Both 1 GiB cases are ignored by default: the
//! functional one runs in the release CI job `pipelines-large` with the other 1 GiB cases (owner decision
//! 2026-11-18), the timed one is `NOT-RUN(HW-REF)` elsewhere.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use pipeline_support::large::LargeFile;
use pipeline_support::media::{WEBP, WORKER_TOKEN, jpeg_bytes, problem_code, volume_files};
use pipeline_support::{Pipeline, uuid_of};
use sc_ids::rollup;
use serde_json::Value;
use uuid::Uuid;

const MIB: usize = 1024 * 1024;
const GIB: usize = 1024 * MIB;
const THUMB_CAP: usize = 2 * MIB;
const ZERO_STREAM: usize = 10 * MIB;
const ANSWER_WITHIN: Duration = Duration::from_secs(10);
const RSS_EVERY: Duration = Duration::from_millis(20);

const SVG: &[u8] = b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"320\" height=\"240\">\
<script>alert(document.domain)</script></svg>";

/// An HTML page whose first 12 bytes are a WebP file header and nothing more of a WebP.
fn html_as_webp() -> Vec<u8> {
    let mut bytes = b"RIFF\x00\x00\x10\x00WEBP".to_vec();
    bytes.extend_from_slice(b"<html><body><script>alert(document.domain)</script></body></html>");
    bytes
}

/// The worker's `PUT outputs/thumb` head of `job`, labelled `image/webp` at 320x240, with `framing` as its last header.
fn output_head(job: Uuid, framing: &str) -> String {
    format!(
        "PUT /api/v1/worker-jobs/{job}/outputs/thumb HTTP/1.1\r\nHost: api\r\nAuthorization: Bearer {WORKER_TOKEN}\r\n\
         X-Worker-Id: w1\r\nContent-Type: image/webp\r\nX-Width: 320\r\nX-Height: 240\r\n{framing}\r\n\r\n"
    )
}

/// The answer to a request head sent with no body byte after it: `(status, code, closed)`, where `closed` says the
/// server ended the connection after its answer instead of waiting for the body.
fn answer_to_head_only(addr: SocketAddr, head: &str) -> (u16, String, bool) {
    let mut stream = TcpStream::connect(addr).expect("connect to the worker listener");
    stream
        .set_read_timeout(Some(ANSWER_WITHIN))
        .expect("read timeout");
    stream.write_all(head.as_bytes()).expect("the request head");
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader
        .read_line(&mut line)
        .expect("an answer before any body byte");
    let status = line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("no status in {line:?}"));
    let mut length = 0;
    loop {
        line.clear();
        reader.read_line(&mut line).expect("a header line");
        let header = line.trim_end();
        if header.is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().expect("a length");
        }
    }
    let mut body = vec![0u8; length];
    reader.read_exact(&mut body).expect("the problem body");
    let code = serde_json::from_slice::<Value>(&body).expect("a problem body")["code"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let mut rest = [0u8; 1];
    let closed = matches!(reader.read(&mut rest), Ok(0));
    (status, code, closed)
}

#[tokio::test(flavor = "multi_thread")]
async fn st_08_3_hostile_thumbs_are_refused_unread_or_by_their_bytes_and_a_trailing_data_webp_is_kept_within_the_cap()
 {
    // Arrange: six photos, their stills jobs held by w1.
    let pipeline = Pipeline::start(&[("derived_max_thumb", "2MiB")]).await;
    let folder = pipeline.folder("st3");
    for seed in 1..=6 {
        pipeline.commit_file(folder, &format!("p{seed}.jpg"), &jpeg_bytes(30_000, seed));
    }
    let jobs: Vec<Uuid> = (0..6)
        .map(|_| pipeline.claim_kind("w1", "image", "stills"))
        .collect();
    let files_before = volume_files(&pipeline.stack.blob_root());
    let mut trailing = WEBP.to_vec();
    trailing.resize(WEBP.len() + MIB, 0xa5);
    let internal = pipeline.stack.ports.internal;
    let post = |job: Uuid, bytes: &[u8]| {
        pipeline.put_output_as("w1", job, "thumb", "image/webp", bytes, Some((320, 240)))
    };

    // Act
    let svg = post(jobs[0], SVG);
    let html = post(jobs[1], &html_as_webp());
    let chunked = answer_to_head_only(
        internal,
        &output_head(jobs[2], "Transfer-Encoding: chunked"),
    );
    let declared = answer_to_head_only(
        internal,
        &output_head(jobs[3], &format!("Content-Length: {ZERO_STREAM}")),
    );
    let over_cap = answer_to_head_only(
        internal,
        &output_head(jobs[4], &format!("Content-Length: {}", THUMB_CAP + 1)),
    );
    let tail = post(jobs[5], &trailing);

    // Assert
    println!(
        "ST-08-3 wire: svg {:?}, html behind a WebP header {:?}, 10 MiB chunked {chunked:?}, 10 MiB declared \
         {declared:?}, cap + 1 {over_cap:?} (status, code, closed after the answer; no body byte sent); WebP + 1 MiB \
         trailing ({} bytes, cap {THUMB_CAP}): {:?}",
        problem_code(&svg),
        problem_code(&html),
        trailing.len(),
        tail.status
    );
    for answer in [&svg, &html] {
        assert_eq!(
            problem_code(answer),
            (422, "output_type_rejected".to_owned())
        );
    }
    assert_eq!(
        (chunked.0, chunked.1.as_str()),
        (411, "length_required"),
        "a chunked output is refused from its head"
    );
    for refused in [&declared, &over_cap] {
        // The HTTP layer refuses a declared length over the kind's cap before 08 is reached (`size_too_large`, as
        // in IT-08-11's wire form); 08's own `output_too_large` is for a stream longer than its declared length.
        assert_eq!((refused.0, refused.1.as_str()), (413, "size_too_large"));
    }
    for (status, _, closed) in [&chunked, &declared, &over_cap] {
        assert!(
            *closed,
            "after {status} the server kept the connection open for the body"
        );
    }
    assert_eq!(
        tail.status, 204,
        "the trailing-data WebP within the cap and bound: {tail:?}"
    );
    let stored = pipeline.derived_rows().await;
    assert_eq!(
        stored.len(),
        1,
        "only the trailing-data WebP is stored: {stored:?}"
    );
    let size = "SELECT coalesce(max(size), 0) FROM derived WHERE account_id = $1";
    let stored_size = pipeline.account_number(size).await;
    assert_eq!(stored_size, i64::try_from(trailing.len()).expect("a size"));
    assert!(
        stored_size <= i64::try_from(THUMB_CAP).expect("a cap"),
        "the cap holds"
    );
    for job in &jobs {
        let (row, _) = pipeline.job(*job).await.expect("the job");
        assert_eq!(
            (row.status.as_str(), row.outcome),
            ("running", None),
            "{job}"
        );
    }
    assert_eq!(volume_files(&pipeline.stack.blob_root()), files_before + 1);
    assert_eq!(pipeline.surplus_blobs().await, Vec::<Uuid>::new());
    pipeline.finish().await;
}

/// `VmRSS` of `pid` in bytes.
fn rss_bytes(pid: u32) -> u64 {
    let status =
        std::fs::read_to_string(format!("/proc/{pid}/status")).expect("read the API's status");
    let kib: u64 = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|value| value.trim().trim_end_matches("kB").trim().parse().ok())
        .expect("a VmRSS line");
    kib * 1024
}

/// What one 1 GiB input fetch measured.
struct Fetch {
    rate_mb_s: f64,
    rss_growth: u64,
    elapsed: Duration,
}

/// A 1 GiB dense file with an MP4 head committed through an upload session, its video job claimed by w1 and its
/// input fetched while the API's resident set is sampled; asserts the bytes and returns the rate and the growth.
async fn fetch_1_gib_input() -> Fetch {
    let pipeline = Pipeline::start(&[]).await;
    let folder = pipeline.folder("pt3");
    let mut file = LargeFile::new("ds25.mp4", GIB, 25);
    let head = b"\x00\x00\x00\x20ftypisom\x00\x00\x02\x00isomiso2avc1mp41";
    file.bytes[..head.len()].copy_from_slice(head);
    let upload = pipeline.started(folder, &file);
    let every: Vec<usize> = (0..file.blocks()).collect();
    pipeline.put_blocks(upload, &file, &every, 4).await;
    let committed = pipeline.commit_upload(upload, folder, &file);
    assert_eq!(committed.status, 200, "{committed:?}");
    let node = pipeline.node(uuid_of(&committed.json(), "node_id"));
    let job = uuid_of(&pipeline.claim("w1", "video").json(), "job_id");

    let pid = pipeline.server.pid();
    let baseline = rss_bytes(pid);
    let (stop, peak) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicU64::new(baseline)),
    );
    let sampler = {
        let (stop, peak) = (stop.clone(), peak.clone());
        thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                peak.fetch_max(rss_bytes(pid), Ordering::SeqCst);
                thread::sleep(RSS_EVERY);
            }
        })
    };
    let started = Instant::now();
    let input = pipeline.job_input("w1", job);
    let elapsed = started.elapsed();
    stop.store(true, Ordering::SeqCst);
    sampler.join().expect("the RSS sampler ran");

    assert_eq!(
        input.status,
        200,
        "{}",
        String::from_utf8_lossy(&input.body)
    );
    assert_eq!(input.length, Some(GIB as u64));
    let blocklist: Vec<String> = input.blocks.iter().map(ToString::to_string).collect();
    assert!(
        blocklist == file.blocklist(),
        "a block differs from the manifest"
    );
    let file_hash = input.file_hash.expect("a file hash").to_string();
    assert_eq!(
        Some(file_hash.as_str()),
        node["content_hash"].as_str(),
        "BLAKE3 equals the manifest"
    );
    assert_eq!(rollup(&input.blocks).to_string(), file_hash);
    pipeline.finish().await;
    Fetch {
        rate_mb_s: GIB as f64 / elapsed.as_secs_f64() / 1e6,
        rss_growth: peak.load(Ordering::SeqCst).saturating_sub(baseline),
        elapsed,
    }
}

fn print_and_check_memory(label: &str, fetch: &Fetch) {
    let growth_mib = fetch.rss_growth as f64 / MIB as f64;
    let verdict = if growth_mib < 64.0 {
        "PASS"
    } else if growth_mib < 200.0 {
        "TARGET-MISSED"
    } else {
        "FAIL"
    };
    println!(
        "PT-08-3 {label}: 1 GiB input in {:?} ({:.1} MB/s); API RSS growth {growth_mib:.1} MiB: {verdict} \
         (target under 64 MiB, fail at 200 MiB)",
        fetch.elapsed, fetch.rate_mb_s
    );
    assert!(
        growth_mib < 200.0,
        "API RSS grew {growth_mib:.1} MiB (fail at 200 MiB)"
    );
    assert!(
        growth_mib < 64.0,
        "API RSS grew {growth_mib:.1} MiB (target under 64 MiB)"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "1 GiB: runs in the release CI job `pipelines-large` (owner decision 2026-11-18)"]
async fn pt_08_3_functional_a_1_gib_worker_input_equals_its_manifest_with_flat_api_memory() {
    // Arrange and Act
    let fetch = fetch_1_gib_input().await;

    // Assert
    print_and_check_memory("functional (rate NOT-RUN(HW-REF))", &fetch);
}

/// PT-08-3 on REF-SRV only: at least 112 MB/s (fail below 90 MB/s) on loopback, with the memory and hash checks.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "NOT-RUN(HW-REF): PT-08-3 input streaming rate is measured on REF-SRV only"]
async fn pt_08_3_a_1_gib_worker_input_streams_at_disk_and_decrypt_speed() {
    // Arrange and Act
    let fetch = fetch_1_gib_input().await;

    // Assert
    print_and_check_memory("REF-SRV", &fetch);
    let verdict = if fetch.rate_mb_s >= 112.0 {
        "PASS"
    } else if fetch.rate_mb_s >= 90.0 {
        "TARGET-MISSED"
    } else {
        "FAIL"
    };
    println!(
        "PT-08-3 input rate {:.1} MB/s: {verdict} (target 112 MB/s, fail below 90 MB/s)",
        fetch.rate_mb_s
    );
    assert!(
        fetch.rate_mb_s >= 90.0,
        "fail below 90 MB/s: {:.1}",
        fetch.rate_mb_s
    );
    assert!(
        fetch.rate_mb_s >= 112.0,
        "target 112 MB/s: {:.1}",
        fetch.rate_mb_s
    );
}
