//! The decoder's `Params` table: the quality values of each `params_version`. A request names a
//! version (`render_still.params_version`, `Plan::Transcode.params_version`) and the decoder
//! looks it up here; the values ship in this binary and never come from the environment
//! (10 section 4, decoder protocol open point 7, decided 2026-11-22).
//!
//! A version this build has no table for is `DecodeError::ProtocolMismatch`: the supervisor and
//! the decoder image disagree on the version tables, which is a clean error, not a violation.
//!
//! Changing any value needs a new version. The CRF and preset of version 1 are the numbers of
//! the AZ-3860 spec, not tuned: tuning them so that derived storage stays within 20 % of the
//! originals (AC-44, NFT-PERF-20) is open point 4 of `worker_job_protocol.md`. The NVENC values
//! of version 1 (v1.1, AZ-3862) are the flags of 10 section 4 plus a rate cap of its own: the bare
//! flags let a 19 Mbit/s phone clip come out at 15.9 Mbit/s, above the compliance bound, and the
//! CPU path's 8M cap left the worst 1 s window of a 4 s clip at 10.02 Mbit; 7M keeps the average
//! and the worst window under 10 (spike record AZ-3862, decision D3, owner to confirm).

use media_shared::decoder_protocol::DecodeError;

/// The `h264_nvenc` settings of a GPU transcode (system-memory frames, no CUDA filter).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NvencParams {
    pub preset: &'static str,
    pub tune: &'static str,
    pub rate_control: &'static str,
    pub cq: u32,
    pub profile: &'static str,
    /// The VBV cap of the GPU encode; NVENC overshoots its `maxrate` more than x264 does.
    pub maxrate: &'static str,
    pub bufsize: &'static str,
}

/// The x264, NVENC and AAC settings of a transcode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VideoParams {
    pub preset: &'static str,
    pub crf: u32,
    pub profile: &'static str,
    pub pix_fmt: &'static str,
    pub maxrate: &'static str,
    pub bufsize: &'static str,
    pub audio_bitrate: &'static str,
    pub audio_channels: u32,
    /// The long edge of the output never exceeds this, whatever the plan's short edge says.
    pub max_long_edge: u32,
    pub nvenc: NvencParams,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Params {
    pub webp_quality: u32,
    pub video: VideoParams,
}

/// `webp_quality` is the value the runner has used since AZ-3857; no contract table states a
/// number (`worker_job_protocol.md` "Output parameters" names the sizes only).
static VERSION_1: Params = Params {
    webp_quality: 80,
    video: VideoParams {
        preset: "veryfast",
        crf: 23,
        profile: "high",
        pix_fmt: "yuv420p",
        maxrate: "8M",
        bufsize: "2M",
        audio_bitrate: "128k",
        audio_channels: 2,
        max_long_edge: 1920,
        nvenc: NVENC_1,
    },
};

const NVENC_1: NvencParams = NvencParams {
    preset: "p5",
    tune: "hq",
    rate_control: "vbr",
    cq: 23,
    profile: "high",
    maxrate: "7M",
    bufsize: "2M",
};

/// Every version this decoder has a table for, oldest first.
static VERSIONS: [(u32, &Params); 1] = [(1, &VERSION_1)];

pub(crate) fn for_version(params_version: u32) -> Result<&'static Params, DecodeError> {
    VERSIONS
        .iter()
        .find(|(version, _)| *version == params_version)
        .map(|(_, params)| *params)
        .ok_or(DecodeError::ProtocolMismatch)
}

/// Every version's table, oldest first: what the start-up NVENC probe proves.
pub(crate) fn all() -> impl Iterator<Item = (u32, &'static Params)> {
    VERSIONS.iter().copied()
}

#[cfg(test)]
mod tests {
    use media_shared::policy::{CURRENT_PARAMS_VERSION, Params as Policy};

    use super::*;

    #[test]
    fn version_1_holds_the_values_of_the_transcode_spec() {
        let params = for_version(1).expect("version 1");

        assert_eq!(params.webp_quality, 80);
        assert_eq!(
            params.video,
            VideoParams {
                preset: "veryfast",
                crf: 23,
                profile: "high",
                pix_fmt: "yuv420p",
                maxrate: "8M",
                bufsize: "2M",
                audio_bitrate: "128k",
                audio_channels: 2,
                max_long_edge: 1920,
                nvenc: NvencParams {
                    preset: "p5",
                    tune: "hq",
                    rate_control: "vbr",
                    cq: 23,
                    profile: "high",
                    maxrate: "7M",
                    bufsize: "2M",
                },
            }
        );
    }

    #[test]
    fn a_version_without_a_table_is_a_protocol_mismatch() {
        for version in [0, 2, 99, u32::MAX] {
            let result = for_version(version);

            assert_eq!(result, Err(DecodeError::ProtocolMismatch), "{version}");
        }
    }

    #[test]
    fn the_long_edge_cap_equals_the_policy_cap_of_the_same_version() {
        let policy = Policy::for_version(CURRENT_PARAMS_VERSION).expect("policy table");

        let cap = for_version(CURRENT_PARAMS_VERSION)
            .expect("decoder table")
            .video
            .max_long_edge;

        assert_eq!(cap, policy.video.max_long_side);
    }
}
