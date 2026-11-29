//! IT-10-20, the metadata-bomb part (G-10-8; owner decision D10 of 2026-11-29, option A: the bounded
//! result is accepted) on the release image with the production flags. A valid 64x64 PNG whose
//! metadata chunk is a decompression bomb is not refused: libvips 8.18.7 reads PNG through libpng
//! 1.6.48 with `png_set_chunk_malloc_max(50 MiB)` and `png_set_chunk_cache_max(100)` (`vipspng.c`),
//! copies at most 50 text chunks into the image metadata (`MAX_PNG_TEXT_CHUNKS`), and the thumbnail
//! keeps none (`keep=none`). Each variant (the recipe next to DS-16 in `test-data.md`) goes to both
//! decoders as `probe` and `render_still`, and every request must end typed: facts, a render whose
//! WebP holds only its picture, or `LimitExceeded{..}` with nothing in `out/`, after which the runner
//! exits hostile-class and Docker restarts it. The container's peak memory (cgroup `memory.peak`,
//! sampled) stays within its limit, a kernel OOM kill inside it is answered `LimitExceeded{memory}`,
//! and the decoder answers `hello` afterwards. Each request is recorded with its answer, its time
//! and the peak.
//!
//! Out of the gate (`decoder-suite.sh` leaves out `measure_*`): the 99 zero-filled chunks, which take
//! the whole photo wall (see its case).
//!
//! Not built: a HEIC whose XMP item is `deflate`-encoded. libheif 1.23.7 in the image is built
//! without zlib (`WITH_HEADER_COMPRESSION=OFF`, `WITH_UNCOMPRESSED_CODEC=OFF`; `libheif.so` links
//! no `libz`), so `file.cc` answers such an item `Unsupported_header_compression_method` without
//! inflating it.

use std::fs;
use std::io::ErrorKind;
use std::time::{Duration, Instant};

use media_shared::decoder_protocol::{DecodeError, LimitKind, Reply, Response};
use media_shared::policy::MediaKind;

use crate::common::Received;
use crate::corpus::{
    UNDER_CHUNK_LIMIT, black_png, compressed_itxt, iccp, many_ztxt_png, metadata_bomb_png,
};
use crate::decoder::{Decoder, Flavor, Job, release_image};
use crate::host::{CgroupPeak, CgroupWatch};
use crate::peer::{photo_limits, probe, render};
use crate::refs::{record, webp_chunks};

const WAIT: Duration = Duration::from_secs(300);
const MIB: u64 = 1 << 20;
const EXIT_HOSTILE: i64 = 3;
/// A 64x64 WebP of the picture alone is far under this (66 bytes for the black one); a text or a
/// profile of the bomb kept in it would not be.
const SMALL_OUTPUT: u64 = 4 << 10;
const BOTH: [Flavor; 2] = [Flavor::Interactive, Flavor::General];
/// Text of letters: libpng keeps a text up to its first NUL, so a zero-filled text would be stored
/// empty and measure only the inflate.
const LETTER: u8 = b'A';

/// How one request ended.
struct End {
    what: &'static str,
    received: Received,
    restarted: bool,
    exit: Option<i64>,
    peak: CgroupPeak,
    /// The names in the job's `out/` after the request.
    outputs: Vec<String>,
    /// `out/result.webp`, when there is one.
    result: Option<Vec<u8>>,
}

fn outcome(received: &Received) -> String {
    match received {
        Received::Reply(Reply::Response(Response::Probe(facts))) => {
            format!("Probe({:?})", facts.kind)
        }
        Received::Reply(Reply::Response(response)) => format!("{response:?}"),
        other => format!("no answer: {other:?}"),
    }
}

fn outputs(job: &Job) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(job.path.join("out"))
        .expect("out/")
        .map(|entry| {
            entry
                .expect("an output")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

fn result_of(job: &Job) -> Option<Vec<u8>> {
    match fs::read(job.out("result.webp")) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => panic!("read out/result.webp: {error}"),
    }
}

/// Sends `png` to a decoder of `flavor` as `probe` and as `render_still` and returns how each request
/// ended. Each request is recorded as soon as it ends (a case that the test runner stops still leaves
/// its finished requests); after a runner that ended, Docker's restart is waited for; the decoder must
/// answer `hello` after the last request and end the group clean (`Decoder::finish`).
fn send(name: &str, png: &[u8], flavor: Flavor) -> Vec<End> {
    let started = Instant::now();
    let mut decoder = Decoder::start(&release_image(), flavor, &[]);
    let (probe_job, render_job) = (decoder.job(png), decoder.job(png));
    let mut peer = decoder.connect();
    record(
        &format!("G-10-8 {name}"),
        &format!(
            "{flavor:?}: file {} KiB, decoder ready in {:.1?}",
            png.len() / 1024,
            started.elapsed()
        ),
    );
    let mut ends = Vec::new();
    for (what, job, request) in [
        ("probe", &probe_job, probe(&probe_job)),
        (
            "render_still",
            &render_job,
            render(&render_job, 320, photo_limits()),
        ),
    ] {
        let before = decoder.state();
        let waiter = decoder.waiter();
        let watch = CgroupWatch::start(&decoder.name);
        let started = Instant::now();
        peer.send(request);
        let received = peer.next_response(WAIT);
        let took = started.elapsed();
        let answered = matches!(received, Received::Reply(Reply::Response(_)));
        let serving = answered && peer.answers_hello(Duration::from_secs(5));
        let exit = if serving {
            None
        } else {
            waiter
                .stopped_within(Duration::from_secs(10))
                .map(|(code, _)| code)
        };
        let peak = watch.stop();
        let (outputs, result) = (outputs(job), result_of(job));
        let memory = peak.memory_bytes.map_or_else(
            || "not readable".to_owned(),
            |bytes| format!("{} MiB", bytes / MIB),
        );
        record(
            &format!("G-10-8 {name}"),
            &format!(
                "{flavor:?} {what}: {} in {took:.2?}, out/ {outputs:?}, runner restarted: {}, exit {exit:?}, container memory.peak {memory}, oom_kill {}",
                outcome(&received),
                !serving,
                peak.oom_kills
            ),
        );
        if !serving {
            peer = decoder.wait_restarted(&before, Duration::from_secs(60));
        }
        ends.push(End {
            what,
            received,
            restarted: !serving,
            exit,
            peak,
            outputs,
            result,
        });
    }
    peer.hello();
    decoder.finish();
    ends
}

/// How far a job's memory may pass its limit before the runner's guard stops it: the guard samples the job's
/// processes, so the peak can exceed the limit by one sampling step (measured 2,062 MiB against the 2,048 MiB
/// limit, General decoder, 99 chunks of 50 MiB, batch 145). The cgroup's own bound (`--memory`) cannot fail a
/// test, because the kernel never lets `memory.peak` pass it; the job limit plus this slack can.
const GUARD_SLACK: u64 = 64 * MIB;

/// The rule of decision D10 for one request on a decoder of `flavor`: a typed answer (facts, a render
/// without metadata, or `LimitExceeded{..}`), memory within the job's limit plus the guard's slack (and the
/// container's), a restart exactly after a limit failure.
fn assert_bounded(name: &str, flavor: Flavor, end: &End) {
    let label = format!("{name}: {flavor:?} {}", end.what);
    let Received::Reply(Reply::Response(answer)) = &end.received else {
        panic!("{label}: no typed answer: {:?}", end.received);
    };
    let peak = end
        .peak
        .memory_bytes
        .unwrap_or_else(|| panic!("{label}: the container's memory.peak is not readable"));
    let bound = flavor
        .memory_bytes()
        .min(photo_limits().memory_bytes + GUARD_SLACK);
    assert!(
        peak <= bound,
        "{label}: memory.peak {} MiB over the job's memory limit plus the guard's slack ({} MiB)",
        peak / MIB,
        bound / MIB
    );
    let limit_failure = matches!(answer, Response::Error(DecodeError::LimitExceeded { .. }));
    let mut expected_outputs: Vec<&str> = Vec::new();
    match answer {
        Response::Probe(facts) if end.what == "probe" => {
            assert_eq!(facts.kind, MediaKind::Photo, "{label}: probe kind");
        }
        Response::ImageResult(result) if end.what == "render_still" => {
            assert_eq!((result.width, result.height), (64, 64), "{label}: size");
            let bytes = end
                .result
                .as_deref()
                .unwrap_or_else(|| panic!("{label}: no out/result.webp"));
            let chunks = webp_chunks(bytes);
            assert!(
                chunks == ["VP8 "] || chunks == ["VP8L"],
                "{label}: the output is not one bare image chunk (metadata or no image), chunks {chunks:?}"
            );
            assert_eq!(result.bytes, bytes.len() as u64, "{label}: reported bytes");
            assert!(
                result.bytes <= SMALL_OUTPUT,
                "{label}: {} output bytes",
                result.bytes
            );
            expected_outputs.push("result.webp");
        }
        _ => assert!(limit_failure, "{label}: answered {answer:?}"),
    }
    assert_eq!(
        end.outputs, expected_outputs,
        "{label}: out/ after {answer:?}"
    );
    assert_eq!(
        end.restarted, limit_failure,
        "{label}: answered {answer:?}; the runner restarted: {}",
        end.restarted
    );
    if limit_failure {
        assert_eq!(
            end.exit,
            Some(EXIT_HOSTILE),
            "{label}: exit code after {answer:?}"
        );
    }
    if end.peak.oom_kills > 0 {
        assert!(
            matches!(
                answer,
                Response::Error(DecodeError::LimitExceeded {
                    limit: LimitKind::Memory
                })
            ),
            "{label}: {} kernel OOM kills in the container, answered {answer:?}",
            end.peak.oom_kills
        );
    }
}

/// Sends `png` to each decoder of `flavors` and asserts the rule on every request.
fn assert_bounded_on(name: &str, png: &[u8], flavors: &[Flavor]) {
    for &flavor in flavors {
        for end in &send(name, png, flavor) {
            assert_bounded(name, flavor, end);
        }
    }
}

/// The bomb of `tests.md` IT-10-20: measured 1 s, 7 MiB, a render with only a `VP8 ` chunk.
#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_metadata_bomb_one_ztxt_of_1_gib_ends_typed_without_metadata_within_memory() {
    // Arrange
    let png = metadata_bomb_png();

    // Act and Assert: probe and render_still on each decoder as shipped
    assert_bounded_on("one zTXt of 1 GiB of zeros", &png, &BOTH);
}

/// Only about 100 chunks are read; measured 18 s and a peak of 1800 MiB of the interactive 2048.
#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_metadata_bomb_1000_ztxt_of_4_mib_ends_typed_without_metadata_within_memory() {
    // Arrange
    let png = many_ztxt_png(1000, LETTER, 4 * MIB);

    // Act and Assert: probe and render_still on each decoder as shipped
    assert_bounded_on(
        "1000 zTXt of 4 MiB of letters each (3.9 GiB in all)",
        &png,
        &BOTH,
    );
}

/// Measured `LimitExceeded{memory}` with a restart: the guard's kill on the general decoder, the
/// kernel's OOM kill of the `vips` child on the interactive one.
#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_metadata_bomb_99_ztxt_of_50_mib_ends_typed_without_metadata_within_memory() {
    // Arrange
    let png = many_ztxt_png(99, LETTER, UNDER_CHUNK_LIMIT);

    // Act and Assert: probe and render_still on each decoder as shipped
    assert_bounded_on(
        "99 zTXt of 50 MiB - 64 KiB of letters each (4.8 GiB in all)",
        &png,
        &BOTH,
    );
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_metadata_bomb_one_compressed_itxt_of_1_gib_ends_typed_without_metadata_within_memory() {
    // Arrange
    let png = black_png(64, 64, &[compressed_itxt("Comment", LETTER, 1 << 30)]);

    // Act and Assert: probe and render_still on each decoder as shipped
    assert_bounded_on("one compressed iTXt of 1 GiB of letters", &png, &BOTH);
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_metadata_bomb_iccp_claiming_1_gib_ends_typed_without_metadata_within_memory() {
    // Arrange
    let png = black_png(64, 64, &[iccp(1 << 30, 1 << 30)]);

    // Act and Assert: probe and render_still on each decoder as shipped
    assert_bounded_on(
        "iCCP whose header claims 1 GiB, inflating to 1 GiB",
        &png,
        &BOTH,
    );
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn it_10_20_metadata_bomb_iccp_of_50_mib_ends_typed_without_metadata_within_memory() {
    // Arrange
    let size = u32::try_from(UNDER_CHUNK_LIMIT).expect("under 4 GiB");
    let png = black_png(64, 64, &[iccp(size, UNDER_CHUNK_LIMIT)]);

    // Act and Assert: probe and render_still on each decoder as shipped
    assert_bounded_on(
        "iCCP of 50 MiB - 64 KiB (header and inflated size agree, no tags)",
        &png,
        &BOTH,
    );
}

/// The same 99 chunks filled with zeros: libpng inflates every one and stores an empty text, so the
/// memory stays small and only the time grows. Out of the gate: measured `probe` 97 s and
/// `render_still` `LimitExceeded{wall}` after the whole 120 s photo wall on one decoder; the bound of
/// the whole job by the wall is gated by `tests/image_hostile.rs`
/// `three_children_that_each_fit_the_wall_cannot_add_up_past_it`.
#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_99_ztxt_chunks_of_zeros_each_just_under_the_per_chunk_limit_interactive() {
    // Arrange
    let png = many_ztxt_png(99, 0, UNDER_CHUNK_LIMIT);

    // Act and Assert: probe and render_still on the interactive decoder
    assert_bounded_on(
        "99 zTXt of 50 MiB - 64 KiB of zeros each (4.8 GiB in all)",
        &png,
        &[Flavor::Interactive],
    );
}
