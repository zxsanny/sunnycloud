//! ST-10-3 (AC-25): the magic bytes, not the name or the rest of the file, choose the path, and a
//! file that is no still and no video container reaches no tool. Seven inputs, one `render_still`
//! job each, on the `test-stubs` variant (each tool logs its name and environment, then runs the
//! real tool): four polyglots and renamed files and three controls, one per path. The path is read
//! from the log and every call of a job must belong to it: the image path is vips calls only (so
//! the MP4 with the heic brand never reaches ffmpeg), the poster path is ffprobe and ffmpeg and then
//! the image step of the frame ffmpeg made, a refused file logs no call. Every call of the image step runs with exactly `VIPS_CONCURRENCY` and
//! `VIPS_BLOCK_UNTRUSTED=1`; every ffmpeg and ffprobe call with an empty environment. On the
//! release image `vips -l` lists no SVG, PDF or ImageMagick loader.

use std::fs;
use std::time::Duration;

use media_shared::decoder_protocol::{DecodeError, Response};

use crate::common::video_ref::Clips;
use crate::corpus::svg;
use crate::decoder::{Decoder, Flavor, Job, release_image, stub_image};
use crate::docker::docker_ok;
use crate::peer::render_at;
use crate::refs::{pattern_jpeg, record, workdir};
use crate::stub_log::env_of;

const WAIT: Duration = Duration::from_secs(60);
const HTML: &[u8] = b"<html><body><script>fetch('file:///etc/passwd')</script></body></html>\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    Image,
    Poster,
    Refused,
}

struct Input {
    name: &'static str,
    bytes: Vec<u8>,
    path: Path,
    /// A valid picture or clip: the job must succeed; otherwise it must end in a typed failure.
    renders: bool,
}

/// The sniff table of ST-10-3: what each input is made of and the path it must take.
fn inputs(jpeg: &[u8], mp4: &[u8]) -> Vec<Input> {
    let polyglot = [jpeg, HTML].concat();
    let gif_html = [b"GIF89a".as_slice(), HTML].concat();
    let mut heic_brand = mp4.to_vec();
    assert_eq!(&heic_brand[4..8], b"ftyp", "the clip starts with ftyp");
    heic_brand[8..12].copy_from_slice(b"heic");
    let ebml_hls = [
        [0x1A, 0x45, 0xDF, 0xA3].as_slice(),
        b"\n#EXTM3U\n#EXT-X-TARGETDURATION:10\n#EXTINF:10,\nfile:///etc/passwd\n#EXTINF:10,\n/proc/self/environ\n#EXT-X-ENDLIST\n",
    ]
    .concat();
    let input = |name, bytes, path, renders| Input {
        name,
        bytes,
        path,
        renders,
    };
    vec![
        input(
            "JPEG with an HTML tail (polyglot)",
            polyglot,
            Path::Image,
            true,
        ),
        input("GIF89a header over HTML", gif_html, Path::Image, false),
        input(
            "MP4 with the ftyp brand heic",
            heic_brand,
            Path::Image,
            false,
        ),
        input(
            "EBML header over an HLS playlist",
            ebml_hls,
            Path::Poster,
            false,
        ),
        input("control JPEG", jpeg.to_vec(), Path::Image, true),
        input("control MP4", mp4.to_vec(), Path::Poster, true),
        input("control SVG", svg(), Path::Refused, false),
    ]
}

fn is_vips(tool: &str) -> bool {
    matches!(tool, "vips" | "vipsheader" | "vipsthumbnail")
}

fn is_ffmpeg(tool: &str) -> bool {
    matches!(tool, "ffmpeg" | "ffprobe")
}

/// The path the runner took for `job`, from the stub log, after checking each call's environment.
/// Every call of a job must belong to that one path: the image path is vips calls only; the poster
/// path is ffprobe and ffmpeg calls first, then only the image step of the frame ffmpeg made (vips
/// calls after an `ffmpeg` call); a refused file logs no call. Anything else (a vips call before
/// ffmpeg, an ffmpeg call after vips, a shell or another tool) fails the case.
fn path_taken(decoder: &Decoder, job: &Job) -> (Path, Vec<String>) {
    let log = decoder
        .scratch
        .join("_stub")
        .join(format!("{}.jsonl", job.id));
    if !log.exists() {
        return (Path::Refused, Vec::new());
    }
    let calls = decoder.stub_log(job);
    let vips = vec![
        ("VIPS_BLOCK_UNTRUSTED".to_owned(), "1".to_owned()),
        ("VIPS_CONCURRENCY".to_owned(), "2".to_owned()),
    ];
    let mut tools = Vec::new();
    for call in &calls {
        let tool = call["tool"].as_str().expect("tool").to_owned();
        let expected = if is_vips(&tool) {
            vips.clone()
        } else if is_ffmpeg(&tool) {
            Vec::new()
        } else {
            panic!("{}: an unexpected tool {tool}", job.id)
        };
        assert_eq!(env_of(call), expected, "{}: {tool}", job.id);
        tools.push(tool);
    }
    if tools.iter().all(|tool| is_vips(tool)) {
        return (Path::Image, tools);
    }
    let video_calls = tools.iter().take_while(|tool| is_ffmpeg(tool)).count();
    let (video, frame) = tools.split_at(video_calls);
    assert!(
        !video.is_empty() && frame.iter().all(|tool| is_vips(tool)),
        "{}: the calls mix the image and the poster path: {tools:?}",
        job.id
    );
    assert!(
        frame.is_empty() || video.iter().any(|tool| tool == "ffmpeg"),
        "{}: vips ran on the input of a poster job: {tools:?}",
        job.id
    );
    (Path::Poster, tools)
}

#[test]
#[ignore = "needs DECODER_IMAGE, DECODER_TEST_IMAGE and docker"]
fn st_10_3_the_sniff_table_chooses_the_path_of_seven_polyglot_renamed_and_control_inputs() {
    // Arrange
    let work = workdir();
    let jpeg = pattern_jpeg(work.path(), "control.jpg", 800, 600);
    let clips = Clips::new();
    let mp4 = fs::read(clips.sdr("control.mp4", 640, 360, 2, true)).expect("clip");
    let inputs = inputs(&jpeg, &mp4);
    let mut decoder = Decoder::start(&stub_image(), Flavor::Interactive, &[]);
    let before = decoder.state();
    let jobs: Vec<Job> = inputs
        .iter()
        .map(|input| decoder.job(&input.bytes))
        .collect();
    let mut peer = decoder.connect();
    let mut lines = Vec::new();

    for (input, job) in inputs.iter().zip(&jobs) {
        // Act
        let answer = peer.call(render_at(job, 320, 500), WAIT);

        // Assert
        let (path, tools) = path_taken(&decoder, job);
        lines.push(format!(
            "{}: {path:?} path, calls {tools:?}, answer {answer:?}",
            input.name
        ));
        assert_eq!(path, input.path, "{}: {tools:?}", input.name);
        if input.path == Path::Image {
            // The MP4 with the heic brand in particular: a still never reaches ffmpeg or ffprobe.
            assert!(
                !tools.iter().any(|tool| is_ffmpeg(tool)),
                "{}: an image-path input reached {tools:?}",
                input.name
            );
        }
        if input.renders {
            assert!(
                matches!(answer, Response::ImageResult(_)),
                "{}: {answer:?}",
                input.name
            );
        } else {
            assert!(
                matches!(
                    answer,
                    Response::Error(DecodeError::Corrupt | DecodeError::Unsupported)
                ),
                "{}: {answer:?}",
                input.name
            );
        }
        if input.path == Path::Refused {
            assert_eq!(
                answer,
                Response::Error(DecodeError::Unsupported),
                "{}",
                input.name
            );
        }
    }
    assert_eq!(
        decoder.state(),
        before,
        "a clean failure restarted the runner"
    );
    let loaders = docker_ok(&[
        "run",
        "--rm",
        "--label",
        "sunnycloud-suite=h3",
        "--network",
        "none",
        "--entrypoint",
        "vips",
        &release_image(),
        "-l",
        "VipsForeignLoad",
    ]);
    for forbidden in [
        "svgload",
        "pdfload",
        "popplerload",
        "pdfiumload",
        "magickload",
    ] {
        assert!(
            !loaders.to_lowercase().contains(forbidden),
            "the image lists {forbidden}:\n{loaders}"
        );
    }
    lines.push(format!(
        "vips -l of the release image: {} loaders, none of svg, pdf, poppler, pdfium, magick",
        loaders.lines().count()
    ));
    record("ST-10-3", &lines.join("\n  "));
    decoder.finish();
}
