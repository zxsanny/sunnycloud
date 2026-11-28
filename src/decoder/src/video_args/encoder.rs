//! The video encoder part of a transcode argv, for each `Encoder` of the plan, and the start-up
//! test encode of the GPU encoder (10 section 4, NVENC [v1.1]). Both encoders take the frames
//! from the same CPU filter chain: the image has no CUDA filter, so NVENC encodes system-memory
//! frames and decoding, scaling and tone mapping stay on the CPU.

use media_shared::policy::Encoder;

use crate::params::VideoParams;

use super::owned;

/// The frame size and length of the test encode: big enough for the encoder's minimum frame size
/// (h264_nvenc refuses 32x32: "Frame Dimension less than the minimum supported value").
const PROBE_SOURCE: &str = "nullsrc=s=256x256:d=0.1";

/// The encoder options after `-vf`. The CPU encoder is capped at the job's cpu limit; the GPU
/// encoder has no thread option.
pub(crate) fn video_encoder_args(encoder: Encoder, cpu: u32, video: &VideoParams) -> Vec<String> {
    match encoder {
        Encoder::Cpu => owned([
            "-c:v",
            "libx264",
            "-preset",
            video.preset,
            "-crf",
            &video.crf.to_string(),
            "-profile:v",
            video.profile,
            "-pix_fmt",
            video.pix_fmt,
            "-maxrate",
            video.maxrate,
            "-bufsize",
            video.bufsize,
            "-threads",
            &cpu.to_string(),
        ]),
        Encoder::Nvenc => nvenc_args(video),
    }
}

/// `h264_nvenc` with the version's quality settings and rate cap and the output pixel format of
/// the CPU path (`-b:v 0` makes `-cq` the quality target; `-maxrate` bounds the result).
fn nvenc_args(video: &VideoParams) -> Vec<String> {
    let nvenc = &video.nvenc;
    owned([
        "-c:v",
        "h264_nvenc",
        "-preset",
        nvenc.preset,
        "-tune",
        nvenc.tune,
        "-rc",
        nvenc.rate_control,
        "-cq",
        &nvenc.cq.to_string(),
        "-b:v",
        "0",
        "-profile:v",
        nvenc.profile,
        "-pix_fmt",
        video.pix_fmt,
        "-maxrate",
        nvenc.maxrate,
        "-bufsize",
        nvenc.bufsize,
    ])
}

/// The one real test encode that proves the GPU encoder at start: a generated source (no input
/// file, the image has no `lavfi` device, so a source filter) through exactly the encoder
/// options of a job, to the null muxer. Listing `-encoders` proves nothing (AC-28).
pub(crate) fn nvenc_probe_args(video: &VideoParams) -> Vec<String> {
    let mut args = owned([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "error",
        "-filter_complex",
        PROBE_SOURCE,
    ]);
    args.extend(nvenc_args(video));
    args.extend(owned(["-f", "null", "-"]));
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version_1() -> &'static VideoParams {
        &crate::params::for_version(1).expect("version 1").video
    }

    #[test]
    fn the_nvenc_options_are_the_spec_flags_with_the_cpu_paths_format_and_a_rate_cap() {
        // Arrange
        let video = version_1();

        // Act
        let args = video_encoder_args(Encoder::Nvenc, 4, video);

        // Assert
        assert_eq!(
            args,
            [
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p5",
                "-tune",
                "hq",
                "-rc",
                "vbr",
                "-cq",
                "23",
                "-b:v",
                "0",
                "-profile:v",
                "high",
                "-pix_fmt",
                "yuv420p",
                "-maxrate",
                "7M",
                "-bufsize",
                "2M",
            ]
        );
    }

    #[test]
    fn only_the_cpu_encoder_is_capped_by_the_cpu_limit() {
        // Arrange
        let video = version_1();

        // Act
        let cpu = video_encoder_args(Encoder::Cpu, 3, video);
        let gpu = video_encoder_args(Encoder::Nvenc, 3, video);

        // Assert
        assert_eq!(cpu[1], "libx264");
        assert_eq!(cpu[cpu.len() - 2..], ["-threads", "3"]);
        assert!(!gpu.iter().any(|arg| arg == "-threads" || arg == "libx264"));
    }

    #[test]
    fn the_probe_is_one_generated_encode_to_null_with_the_job_options() {
        // Arrange
        let video = version_1();

        // Act
        let args = nvenc_probe_args(video);

        // Assert
        let mut expected = owned([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-filter_complex",
            "nullsrc=s=256x256:d=0.1",
        ]);
        expected.extend(video_encoder_args(Encoder::Nvenc, 1, version_1()));
        expected.extend(owned(["-f", "null", "-"]));
        assert_eq!(args, expected);
        assert!(
            !args
                .iter()
                .any(|arg| arg == "-i" || arg == "lavfi" || arg == "-encoders")
        );
    }

    #[test]
    fn no_nvenc_argv_names_a_cuda_filter_or_a_hardware_frame_option() {
        // Arrange
        let video = version_1();

        // Act
        let mut every = nvenc_probe_args(video);
        every.extend(video_encoder_args(Encoder::Nvenc, 4, video));

        // Assert
        for arg in every {
            assert!(
                !arg.contains("cuda") && !arg.contains("hwaccel") && !arg.contains("npp"),
                "{arg}"
            );
        }
    }
}
