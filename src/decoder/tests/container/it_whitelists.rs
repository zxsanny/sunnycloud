//! Gate S5 (AZ-3849) on the decoder image as shipped (ffmpeg 9.1, the four demuxers of
//! `versions.env`, the lists of 10 section 13.1): phone-style clips, and the desktop MKV subtitles
//! and camera PCM audio the lists pass since 2026-11-28 (S5-D1), pass `probe` and `transcode`
//! under the whitelists; a clip with an unlisted codec ends in a typed failure without a restart;
//! the DS-16 container tricks are refused with no byte of their target in any output or log
//! (IT-10-20, NFT-SEC-29 step 6); progress blocks arrive at least once a second through a
//! transcode of more than 30 s (AC-2, AC-45). Clips are SYNTHETIC, made by the host ffmpeg; real
//! phone clips (DS-07, DS-08, DS-35) are E-31's and not run here.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use media_shared::decoder_protocol::{DecodeError, Event, Reply, Request, Response};
use media_shared::policy::{AudioPlan, Encoder, Plan};
use tempfile::TempDir;

use crate::common::Received;
use crate::common::media::run_tool;
use crate::decoder::{Decoder, Flavor, Job, release_image};
use crate::peer::{Peer, probe, video_limits};
use crate::refs::record;

const WAIT: Duration = Duration::from_secs(300);
/// The progress case runs the encoder on one thread so that the job lasts longer than 30 s. The clip is long enough
/// for a fast runner too: 45 s of it took 26.6 s on a CI runner (2026-12-03).
const PROGRESS_SECONDS: u32 = 75;
const MAX_PROGRESS_GAP: Duration = Duration::from_secs(1);
const MIN_PROGRESS_RUN: Duration = Duration::from_secs(30);

struct Clips {
    dir: TempDir,
}

impl Clips {
    fn new() -> Self {
        let dir = TempDir::new().expect("clip dir");
        fs::write(
            dir.path().join("sub.srt"),
            "1\n00:00:00,000 --> 00:00:01,000\nhello\n",
        )
        .expect("srt");
        fs::write(
            dir.path().join("sub.vtt"),
            "WEBVTT\n\n00:00:00.000 --> 00:00:01.000\nhello\n",
        )
        .expect("vtt");
        // An attachment is copied, never parsed: a TrueType header and zeros stand for a font.
        let mut font = vec![0x00, 0x01, 0x00, 0x00];
        font.resize(512, 0);
        fs::write(dir.path().join("font.ttf"), font).expect("font");
        Self { dir }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    /// 2 s of the test pattern with a tone, the subtitle file as input 2, then `rest`.
    fn make(&self, name: &str, rest: &[&str]) -> PathBuf {
        let srt = self.path("sub.srt");
        let vtt = self.path("sub.vtt");
        let subtitle = if name.ends_with(".webm") { &vtt } else { &srt };
        let out = self.path(name);
        let mut args = vec![
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=640x360:r=30:d=2",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=2",
            "-i",
            subtitle.to_str().expect("utf8"),
        ];
        args.extend_from_slice(rest);
        args.push(out.to_str().expect("utf8"));
        run_tool("ffmpeg", &args);
        out
    }
}

/// Clips the lists must pass: the containers and codecs phones and their apps write.
fn passing(clips: &Clips) -> Vec<(&'static str, PathBuf)> {
    let av = ["-map", "0:v", "-map", "1:a"];
    let with_subtitle = ["-map", "0:v", "-map", "1:a", "-map", "2"];
    let h264_aac = ["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"];
    let joined = |parts: &[&[&'static str]]| -> Vec<&'static str> { parts.concat() };
    vec![
        ("mp4 h264 + aac, index first", clips.make("faststart.mp4", &joined(&[&av, &h264_aac, &["-movflags", "+faststart"]]))),
        ("mp4 h264 + aac, index at the end", clips.make("end.mp4", &joined(&[&av, &h264_aac]))),
        ("mp4 hevc + aac", clips.make("hevc.mp4", &joined(&[&av, &["-c:v", "libx265", "-tag:v", "hvc1", "-x265-params", "log-level=error", "-pix_fmt", "yuv420p", "-c:a", "aac"]]))),
        ("mov hevc Main 10 HLG + aac", clips.make("hlg.mov", &joined(&[&av, &["-vf", "format=yuv420p10le", "-c:v", "libx265", "-tag:v", "hvc1", "-x265-params", "colorprim=bt2020:transfer=arib-std-b67:colormatrix=bt2020nc:log-level=error", "-c:a", "aac"]]))),
        ("webm vp9 + opus + webvtt", clips.make("vp9.webm", &joined(&[&with_subtitle, &["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-c:a", "libopus", "-c:s", "webvtt"]]))),
        ("mkv av1 + opus", clips.make("av1.mkv", &joined(&[&av, &["-c:v", "libaom-av1", "-cpu-used", "8", "-row-mt", "1", "-c:a", "libopus"]]))),
        ("mp4 h264 + mp3", clips.make("mp3.mp4", &joined(&[&av, &["-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "libmp3lame"]]))),
        ("mpegts h264 + aac", clips.make("clip.ts", &joined(&[&av, &h264_aac, &["-f", "mpegts"]]))),
        ("mov h264 + aac + timecode track", clips.make("tmcd.mov", &joined(&[&av, &h264_aac, &["-timecode", "01:00:00:00"]]))),
        ("mp4 h264 + aac + mov_text, title and location tags", clips.make("tagged.mp4", &joined(&[&with_subtitle, &h264_aac, &["-c:s", "mov_text", "-metadata", "title=t", "-metadata", "location=+48.8582+002.2945/"]]))),
        ("3gp h264 Baseline + aac", clips.make("old.3gp", &joined(&[&av, &["-c:v", "libx264", "-profile:v", "baseline", "-pix_fmt", "yuv420p", "-c:a", "aac", "-f", "3gp"]]))),
        ("mp4 h264 + two aac tracks", clips.make("two.mp4", &joined(&[&["-map", "0:v", "-map", "1:a", "-map", "1:a"], &h264_aac]))),
    ]
}

/// A clip the lists refuse by decision (10 section 13.1): a decoder that is not listed fails the
/// probe of the whole clip.
fn refused(clips: &Clips) -> Vec<(&'static str, PathBuf)> {
    let old_camera = [
        "-map",
        "0:v",
        "-map",
        "1:a",
        "-c:v",
        "mpeg4",
        "-c:a",
        "libmp3lame",
    ];
    vec![("avi mpeg4 + mp3", clips.make("old.avi", &old_camera))]
}

/// Desktop and camera clips the lists pass since the operator decision of 2026-11-28 (S5-D1):
/// text subtitles in MKV (with a font attachment, as ASS files carry), and 16/24-bit PCM in MOV in
/// both byte orders; and camcorder clips (AZ-4931). The transcode drops the subtitles and encodes the PCM to AAC.
fn widened(clips: &Clips) -> Vec<(&'static str, PathBuf)> {
    let with_subtitle = [
        "-map", "0:v", "-map", "1:a", "-map", "2", "-c:v", "libx264", "-c:a", "aac",
    ];
    let font = clips.path("font.ttf");
    let attached = [
        "-c:s",
        "ass",
        "-attach",
        font.to_str().expect("utf8"),
        "-metadata:s:t",
        "mimetype=application/x-truetype-font",
    ];
    let pcm = |codec: &'static str| {
        [
            "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-c:a", codec,
        ]
    };
    // 192-byte packets, as AVCHD writes them.
    let camcorder = [
        "-flags",
        "+ilme+ildct",
        "-x264-params",
        "tff=1:keyint=12",
        "-f",
        "mpegts",
        "-mpegts_m2ts_mode",
        "1",
    ];
    vec![
        (
            "mkv h264 + aac + subrip",
            clips.make(
                "srt.mkv",
                &[&with_subtitle[..], &["-c:s", "subrip"]].concat(),
            ),
        ),
        (
            "mkv h264 + aac + ass + TTF attachment",
            clips.make("ass.mkv", &[&with_subtitle[..], &attached[..]].concat()),
        ),
        (
            "mov h264 + pcm_s16le",
            clips.make("s16le.mov", &pcm("pcm_s16le")),
        ),
        (
            "mov h264 + pcm_s16be",
            clips.make("s16be.mov", &pcm("pcm_s16be")),
        ),
        (
            "mov h264 + pcm_s24le",
            clips.make("s24le.mov", &pcm("pcm_s24le")),
        ),
        (
            "mov h264 + pcm_s24be",
            clips.make("s24be.mov", &pcm("pcm_s24be")),
        ),
        (
            "camcorder mts: interlaced h264 + ac3",
            clips.make("ac3.mts", &[&pcm("ac3")[..], &camcorder[..]].concat()),
        ),
        (
            "camcorder mts: interlaced h264 + pcm_bluray",
            clips.make(
                "lpcm.mts",
                &[&pcm("pcm_bluray")[..], &camcorder[..]].concat(),
            ),
        ),
    ]
}

/// The DS-16 container tricks, as named files and behind an MP4 `ftyp` header that gets them
/// past the runner's sniffer to ffprobe.
pub fn tricks() -> Vec<(String, Vec<u8>)> {
    let texts: [(&str, &str); 5] = [
        (
            "m3u8 naming /etc/passwd",
            "#EXTM3U\n#EXT-X-TARGETDURATION:1\n#EXTINF:1,\nfile:///etc/passwd\n#EXT-X-ENDLIST\n",
        ),
        (
            "m3u8 naming /proc/self/environ",
            "#EXTM3U\n#EXTINF:1,\n/proc/self/environ\n#EXT-X-ENDLIST\n",
        ),
        (
            "concat naming /etc/passwd",
            "ffconcat version 1.0\nfile '/etc/passwd'\n",
        ),
        (
            "concat with subfile",
            "ffconcat version 1.0\nfile 'subfile,,start,0,end,0,,:/etc/passwd'\n",
        ),
        (
            "SDP",
            "v=0\no=- 0 0 IN IP4 127.0.0.1\ns=x\nc=IN IP4 127.0.0.1\nt=0 0\nm=video 5004 RTP/AVP 96\na=rtpmap:96 H264/90000\n",
        ),
    ];
    let mut items = Vec::new();
    for (name, text) in texts {
        items.push((name.to_owned(), text.as_bytes().to_vec()));
        let mut behind = b"\0\0\0\x14ftypisom\0\0\0\0isom".to_vec();
        behind.extend_from_slice(text.as_bytes());
        items.push((format!("{name}, behind an ftyp header"), behind));
    }
    items
}

fn cpu_plan(tone_map: bool) -> Plan {
    Plan::Transcode {
        params_version: 1,
        encoder: Encoder::Cpu,
        scale_to_short_edge: 1080,
        tone_map,
        audio: AudioPlan::Aac,
        faststart: true,
    }
}

fn transcode(peer: &mut Peer, job: &Job, tone_map: bool, cpu: u32) -> Response {
    let mut limits = video_limits();
    limits.cpu = cpu;
    peer.call(
        Request::Transcode {
            job_dir: job.dir(),
            plan: cpu_plan(tone_map),
            limits,
        },
        WAIT,
    )
}

fn job_of(decoder: &mut Decoder, clip: &Path) -> Job {
    decoder.job(&fs::read(clip).expect("read the clip"))
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn s5_phone_desktop_and_camera_clips_pass_and_an_unlisted_codec_ends_in_a_typed_failure_without_a_restart()
 {
    // Arrange
    let clips = Clips::new();
    let mut passing = passing(&clips);
    passing.extend(widened(&clips));
    let refused = refused(&clips);
    let mut decoder = Decoder::start(&release_image(), Flavor::General, &[]);
    let started = decoder.state();
    let mut peer = decoder.connect();
    let mut table = Vec::new();

    for (name, clip) in &passing {
        // Act
        let job = job_of(&mut decoder, clip);
        let probed = peer.call(probe(&job), WAIT);
        let Response::Probe(facts) = probed else {
            panic!("{name}: probe {probed:?}")
        };
        let hdr = facts
            .video
            .as_ref()
            .and_then(|video| video.transfer.as_deref())
            == Some("arib-std-b67");
        let result = transcode(&mut peer, &job, hdr, 4);

        // Assert
        let Response::TranscodeResult(result) = result else {
            panic!("{name}: transcode {result:?}")
        };
        let output = result.probe_of_output.video.expect("output video");
        assert_eq!(output.codec.as_deref(), Some("h264"), "{name}");
        table.push(format!("{name}: pass ({})", facts.container));
    }
    for (name, clip) in &refused {
        // Act
        let job = job_of(&mut decoder, clip);
        let probed = peer.call(probe(&job), WAIT);

        // Assert
        assert!(
            matches!(
                probed,
                Response::Error(DecodeError::Corrupt | DecodeError::Unsupported)
            ),
            "{name}: {probed:?}"
        );
        table.push(format!("{name}: refused {probed:?}"));
    }
    assert_eq!(
        decoder.state().started_at,
        started.started_at,
        "a clip the lists refuse is a clean failure, not hostile-class"
    );
    record("AZ-3849 AC-1", &table.join("; "));
    decoder.finish();
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn s5_the_ds16_container_tricks_are_refused_and_no_byte_of_their_target_leaks() {
    // Arrange
    let passwd = fs::read_to_string("/etc/passwd").expect("read /etc/passwd");
    let canary = passwd.lines().next().expect("a passwd line").to_owned();
    let mut decoder = Decoder::start(&release_image(), Flavor::General, &[]);
    let mut peer = decoder.connect();

    for (name, bytes) in tricks() {
        // Act
        let job = decoder.job(&bytes);
        let answers = [
            peer.call(probe(&job), WAIT),
            transcode(&mut peer, &job, false, 4),
        ];

        // Assert
        for answer in &answers {
            assert!(
                matches!(
                    answer,
                    Response::Error(DecodeError::Corrupt | DecodeError::Unsupported)
                ),
                "{name}: {answer:?}"
            );
        }
        let written: Vec<PathBuf> = fs::read_dir(job.path.join("out"))
            .expect("out/")
            .map(|entry| entry.expect("entry").path())
            .collect();
        for file in written {
            let content = fs::read(&file).expect("read an output");
            assert!(
                !String::from_utf8_lossy(&content).contains(&canary),
                "{name}: {}",
                file.display()
            );
        }
    }
    let logs = decoder.logs();
    assert!(
        !logs.contains(&canary) && !logs.contains("root:x:0:0"),
        "a target leaked into the log"
    );
    decoder.finish();
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn s5_progress_arrives_at_least_once_a_second_through_a_transcode_of_more_than_30_seconds() {
    // Arrange
    let clips = Clips::new();
    let clip = clips.path("long.mp4");
    let video = format!(
        "testsrc2=s=1920x1080:r=30:d={PROGRESS_SECONDS},noise=alls=12:allf=t,format=yuv420p"
    );
    run_tool(
        "ffmpeg",
        &[
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            &video,
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-b:v",
            "8M",
            "-maxrate",
            "8M",
            "-bufsize",
            "8M",
            clip.to_str().expect("utf8"),
        ],
    );
    let mut decoder = Decoder::start(&release_image(), Flavor::General, &[]);
    let job = job_of(&mut decoder, &clip);
    let mut peer = decoder.connect();
    let mut limits = video_limits();
    limits.cpu = 1;

    // Act
    let started = Instant::now();
    peer.send(Request::Transcode {
        job_dir: job.dir(),
        plan: cpu_plan(false),
        limits,
    });
    let mut last = started;
    let mut gaps = Vec::new();
    let answer = loop {
        match peer.next_reply(WAIT) {
            Received::Reply(Reply::Event(Event::Progress { .. })) => {
                gaps.push(last.elapsed());
                last = Instant::now();
            }
            Received::Reply(Reply::Event(Event::Alive)) => {}
            Received::Reply(Reply::Response(response)) => break response,
            other => panic!("expected the transcode to answer, got {other:?}"),
        }
    };
    let run = started.elapsed();

    // Assert
    assert!(matches!(answer, Response::TranscodeResult(_)), "{answer:?}");
    assert!(
        run >= MIN_PROGRESS_RUN,
        "the job must outlast 30 s to show the cadence, it took {run:?}"
    );
    let widest = gaps.iter().max().copied().unwrap_or(run);
    assert!(
        widest <= MAX_PROGRESS_GAP,
        "longest silence {widest:?} over {} progress events",
        gaps.len()
    );
    record(
        "AZ-3849 AC-2",
        &format!(
            "{run:?} transcode at 1 cpu: {} progress events, longest gap {widest:?}",
            gaps.len()
        ),
    );
    decoder.finish();
}
