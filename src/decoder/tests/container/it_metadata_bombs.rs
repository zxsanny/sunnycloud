//! G-10-8 measurements (AZ-3865): PNG metadata decompression bombs on the release image, for the
//! variants that a per-chunk inflate limit alone does not cover (many chunks, compressed `iTXt`,
//! `iCCP`). libvips 8.18.7 reads PNG through libpng 1.6.48 with `png_set_chunk_malloc_max(50 MiB)`
//! and `png_set_chunk_cache_max(100)` (`vipspng.c`) and copies at most 50 text chunks into the image
//! metadata (`MAX_PNG_TEXT_CHUNKS`). Each variant goes to both decoders as `probe` and
//! `render_still`; the record holds the answer, whether the runner restarted, the container's peak
//! memory (cgroup `memory.peak`, sampled, and the `oom_kill` count) and the wall time.
//!
//! These cases measure and decide nothing, so they stay out of the gate (`decoder-suite.sh` leaves
//! out `measure_*`). Each fails only on an untyped end: no answer on the connection (an OOM-killed or
//! lost runner) instead of a typed reply.
//!
//! Not built: a HEIC whose XMP item is `deflate`-encoded. libheif 1.23.7 in the image is built
//! without zlib (`WITH_HEADER_COMPRESSION=OFF`, `WITH_UNCOMPRESSED_CODEC=OFF`; `libheif.so` links
//! no `libz`), so `file.cc` answers such an item `Unsupported_header_compression_method` without
//! inflating it.

use std::time::{Duration, Instant};

use media_shared::decoder_protocol::{Reply, Response};

use crate::common::Received;
use crate::corpus::{
    UNDER_CHUNK_LIMIT, black_png, compressed_itxt, iccp, many_ztxt_png, metadata_bomb_png,
};
use crate::decoder::{Decoder, Flavor, release_image};
use crate::host::CgroupWatch;
use crate::peer::{photo_limits, probe, render};
use crate::refs::record;

const WAIT: Duration = Duration::from_secs(300);
const MIB: u64 = 1 << 20;

fn outcome(received: &Received) -> String {
    match received {
        Received::Reply(Reply::Response(Response::Probe(facts))) => {
            format!("Probe({:?})", facts.kind)
        }
        Received::Reply(Reply::Response(response)) => format!("{response:?}"),
        other => format!("no answer: {other:?}"),
    }
}

const BOTH: [Flavor; 2] = [Flavor::Interactive, Flavor::General];

/// Sends `png` to each decoder of `flavors` as `probe` and as `render_still`, records each request
/// as soon as it ends (a case that the test runner stops still leaves its finished requests), and
/// fails on an untyped end.
fn measure(name: &str, png: &[u8], flavors: &[Flavor]) {
    let mut untyped = Vec::new();
    for &flavor in flavors {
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
        for (what, request) in [
            ("probe", probe(&probe_job)),
            ("render_still", render(&render_job, 320, photo_limits())),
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
            let memory = peak.memory_bytes.map_or_else(
                || "not readable".to_owned(),
                |bytes| format!("{} MiB", bytes / MIB),
            );
            record(
                &format!("G-10-8 {name}"),
                &format!(
                    "{flavor:?} {what}: {} in {took:.2?}, runner restarted: {}, exit {exit:?}, container memory.peak {memory}, oom_kill {}",
                    outcome(&received),
                    !serving,
                    peak.oom_kills
                ),
            );
            if !answered {
                untyped.push(format!("{flavor:?} {what}: {}", outcome(&received)));
            }
            if !serving {
                peer = decoder.wait_restarted(&before, Duration::from_secs(60));
            }
        }
        decoder.finish();
    }
    assert!(untyped.is_empty(), "{name}: untyped ends {untyped:?}");
}

/// Text of letters: libpng keeps a text up to its first NUL, so a zero-filled text would be stored
/// empty and measure only the inflate.
const LETTER: u8 = b'A';

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_one_ztxt_of_1_gib_of_zeros() {
    // Arrange
    let png = metadata_bomb_png();

    // Act and Assert: each request is recorded; the case fails only on an untyped end
    measure("one zTXt of 1 GiB of zeros", &png, &BOTH);
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_1000_ztxt_chunks_of_4_mib_of_text_each() {
    // Arrange
    let png = many_ztxt_png(1000, LETTER, 4 * MIB);

    // Act and Assert: each request is recorded; the case fails only on an untyped end
    measure(
        "1000 zTXt of 4 MiB of letters each (3.9 GiB in all)",
        &png,
        &BOTH,
    );
}

/// One decoder per case: the requests can take minutes, and the test runner stops a case after 10
/// minutes (`src/.config/nextest.toml`).
fn many_chunks_under_the_limit(flavor: Flavor) {
    // Arrange
    let png = many_ztxt_png(99, LETTER, UNDER_CHUNK_LIMIT);

    // Act and Assert: each request is recorded; the case fails only on an untyped end
    measure(
        "99 zTXt of 50 MiB - 64 KiB of letters each (4.8 GiB in all)",
        &png,
        &[flavor],
    );
}

/// The same chunks filled with zeros: libpng inflates every one and stores an empty text, so the
/// memory stays small and only the time grows, up to the job's wall limit.
#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_99_ztxt_chunks_of_zeros_each_just_under_the_per_chunk_limit_interactive() {
    // Arrange
    let png = many_ztxt_png(99, 0, UNDER_CHUNK_LIMIT);

    // Act and Assert: each request is recorded; the case fails only on an untyped end
    measure(
        "99 zTXt of 50 MiB - 64 KiB of zeros each (4.8 GiB in all)",
        &png,
        &[Flavor::Interactive],
    );
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_99_ztxt_chunks_of_text_each_just_under_the_per_chunk_limit_interactive() {
    many_chunks_under_the_limit(Flavor::Interactive);
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_99_ztxt_chunks_of_text_each_just_under_the_per_chunk_limit_general() {
    many_chunks_under_the_limit(Flavor::General);
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_one_compressed_itxt_of_1_gib_of_text() {
    // Arrange
    let png = black_png(64, 64, &[compressed_itxt("Comment", LETTER, 1 << 30)]);

    // Act and Assert: each request is recorded; the case fails only on an untyped end
    measure("one compressed iTXt of 1 GiB of letters", &png, &BOTH);
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_an_iccp_profile_claiming_and_inflating_to_1_gib() {
    // Arrange
    let png = black_png(64, 64, &[iccp(1 << 30, 1 << 30)]);

    // Act and Assert: each request is recorded; the case fails only on an untyped end
    measure(
        "iCCP whose header claims 1 GiB, inflating to 1 GiB",
        &png,
        &BOTH,
    );
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn measure_g_10_8_an_iccp_profile_just_under_the_per_chunk_limit() {
    // Arrange
    let size = u32::try_from(UNDER_CHUNK_LIMIT).expect("under 4 GiB");
    let png = black_png(64, 64, &[iccp(size, UNDER_CHUNK_LIMIT)]);

    // Act and Assert: each request is recorded; the case fails only on an untyped end
    measure(
        "iCCP of 50 MiB - 64 KiB (header and inflated size agree, no tags)",
        &png,
        &BOTH,
    );
}
