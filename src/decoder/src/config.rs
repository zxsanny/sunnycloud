//! The runner's view of the `decoder-runner` config section: what the socket loop, the safe
//! open and the watchdog read. The remaining keys (memory poll, pixel and codec limits, `nvenc`)
//! belong to the executors.

use std::path::PathBuf;
use std::time::Duration;

use sc_config::{ConfigError, ConfigSources, DecoderSettings, KeyProblem, Reason, load};

use crate::limits::{Ceilings, JobLimits};

/// How long a stopping job may take to return after its cancel flag is set.
const CANCEL_WAIT: Duration = Duration::from_secs(4);
/// The only values of `nvenc` (10 section 6, the same two the supervisor accepts).
const NVENC_ON: &str = "on";
const NVENC_OFF: &str = "off";

#[derive(Debug, Clone)]
pub struct RunnerConfig {
    pub socket_path: PathBuf,
    pub socket_gid: Option<u32>,
    /// The tree every `job_dir` must lie in.
    pub scratch_root: PathBuf,
    pub alive_interval: Duration,
    /// How long the main loop may stay silent before the runner aborts itself.
    pub watchdog: Duration,
    /// A write that blocks this long (a supervisor that stopped reading) ends the connection.
    pub write_timeout: Duration,
    pub cancel_wait: Duration,
    pub ceilings: Ceilings,
    /// How often the guard reads the memory of a child's process group.
    pub memory_poll_interval: Duration,
    /// An image above this many pixels is refused from its header, before any decode.
    pub photo_max_pixels: u64,
    /// `nvenc = on`: the start-up test encode of the GPU encoder runs (AC-28, v1.1).
    pub nvenc: bool,
}

impl RunnerConfig {
    /// Binds and validates the section; a refusal lists every problem.
    pub fn load(sources: &ConfigSources) -> Result<Self, ConfigError> {
        let settings = load::<DecoderSettings>(sources)?;
        Self::from_settings(&settings)
    }

    fn from_settings(settings: &DecoderSettings) -> Result<Self, ConfigError> {
        let mut problems = Vec::new();
        let socket_gid = settings
            .decoder_gid
            .and_then(|gid| match u32::try_from(gid) {
                Ok(gid) => Some(gid),
                Err(_) => {
                    problems.push(KeyProblem::new(
                        "decoder_gid",
                        Reason::OutOfRange {
                            min: "0".into(),
                            max: u32::MAX.to_string(),
                        },
                    ));
                    None
                }
            });
        let alive_interval = settings.decoder_alive_interval.get();
        require_nonzero(
            "decoder_alive_interval",
            alive_interval.is_zero(),
            &mut problems,
        );
        let watchdog = settings.decoder_watchdog.get();
        if watchdog <= alive_interval {
            problems.push(KeyProblem::new(
                "decoder_watchdog",
                Reason::OutOfRange {
                    min: "above decoder_alive_interval".into(),
                    max: "no maximum".into(),
                },
            ));
        }
        let scratch_root = PathBuf::from(&settings.decoder_scratch_root);
        if !scratch_root.is_absolute() {
            problems.push(KeyProblem::new("decoder_scratch_root", Reason::WrongType));
        }
        let photo = job_limits(
            settings.photo_cpu,
            settings.photo_memory.bytes(),
            settings.photo_job_timeout.get(),
            settings.decoder_stall_kill.get(),
            settings.decoder_max_output_photo.bytes(),
        );
        let video = job_limits(
            settings.video_cpu,
            settings.video_memory.bytes(),
            settings.video_job_timeout.get(),
            settings.decoder_stall_kill.get(),
            settings.decoder_max_output_video.bytes(),
        );
        let memory_poll_interval = settings.decoder_memory_poll_interval.get();
        require_nonzero(
            "decoder_memory_poll_interval",
            memory_poll_interval.is_zero(),
            &mut problems,
        );
        require_nonzero(
            "photo_max_pixels",
            settings.photo_max_pixels == 0,
            &mut problems,
        );
        // The table refuses a zero cpu, memory and output ceiling in every environment; a duration's floor binds in
        // production only, so a zero job timeout in development or test is refused here.
        require_nonzero("photo_job_timeout", photo.wall.is_zero(), &mut problems);
        require_nonzero("video_job_timeout", video.wall.is_zero(), &mut problems);
        require_nonzero(
            "decoder_stall_kill",
            photo.stall_timeout.is_zero(),
            &mut problems,
        );
        let nvenc = settings.nvenc == NVENC_ON;
        if !nvenc && settings.nvenc != NVENC_OFF {
            problems.push(KeyProblem::new("nvenc", Reason::WrongType));
        }
        if !problems.is_empty() {
            return Err(ConfigError::Invalid(problems));
        }
        Ok(Self {
            socket_path: PathBuf::from(&settings.decoder_socket_path),
            socket_gid,
            scratch_root,
            alive_interval,
            watchdog,
            // Half the watchdog: a write blocked by a supervisor that stopped reading ends that connection
            // before the silent main loop would make the watchdog abort the whole runner.
            write_timeout: watchdog / 2,
            cancel_wait: CANCEL_WAIT,
            ceilings: Ceilings { photo, video },
            memory_poll_interval,
            photo_max_pixels: settings.photo_max_pixels,
            nvenc,
        })
    }
}

/// A zero value would make the runner unusable (a timer that fires at once, a job it cannot run); the protocol range is 1
/// and up.
fn require_nonzero(key: &str, is_zero: bool, problems: &mut Vec<KeyProblem>) {
    if is_zero {
        problems.push(KeyProblem::new(
            key,
            Reason::OutOfRange {
                min: "1".into(),
                max: "no maximum".into(),
            },
        ));
    }
}

fn job_limits(
    cpu: u64,
    memory_bytes: u64,
    wall: Duration,
    stall_timeout: Duration,
    max_output_bytes: u64,
) -> JobLimits {
    JobLimits {
        // A request's cpu is a `u32`, so a larger ceiling clamps nothing.
        cpu: u32::try_from(cpu).unwrap_or(u32::MAX),
        memory_bytes,
        wall,
        stall_timeout,
        max_output_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sources(vars: &[(&str, &str)]) -> ConfigSources {
        let mut sources = ConfigSources::default();
        for (key, value) in vars {
            sources.env.insert((*key).into(), (*value).into());
        }
        sources
    }

    #[test]
    fn defaults_bind_the_documented_ceilings() {
        let config = RunnerConfig::load(&sources(&[])).expect("defaults are valid");

        assert_eq!(config.ceilings.photo.cpu, 2);
        assert_eq!(config.ceilings.photo.memory_bytes, 2 << 30);
        assert_eq!(config.ceilings.photo.wall, Duration::from_secs(120));
        assert_eq!(config.ceilings.video.cpu, 4);
        assert_eq!(config.ceilings.video.max_output_bytes, 10 << 30);
        assert_eq!(config.ceilings.video.stall_timeout, Duration::from_secs(90));
        assert_eq!(config.alive_interval, Duration::from_secs(5));
        assert_eq!(config.memory_poll_interval, Duration::from_secs(1));
        assert_eq!(config.photo_max_pixels, 250_000_000);
    }

    #[test]
    fn an_invalid_duration_and_an_unknown_variable_are_both_listed() {
        let result = RunnerConfig::load(&sources(&[
            ("SUNNYCLOUD_DECODER_ALIVE_INTERVAL", "banana"),
            ("SUNNYCLOUD_NOT_A_KEY", "1"),
        ]));

        let Err(ConfigError::Invalid(problems)) = result else {
            panic!("expected a refusal, got {result:?}");
        };
        let keys: Vec<&str> = problems.iter().map(|p| p.key.as_str()).collect();
        assert!(keys.contains(&"decoder_alive_interval"), "{keys:?}");
        assert!(keys.contains(&"SUNNYCLOUD_NOT_A_KEY"), "{keys:?}");
    }

    #[test]
    fn a_gid_above_u32_and_a_zero_interval_are_refused() {
        let result = RunnerConfig::load(&sources(&[
            ("SUNNYCLOUD_DECODER_GID", "4294967296"),
            ("SUNNYCLOUD_ENVIRONMENT", "development"),
            ("SUNNYCLOUD_DECODER_ALIVE_INTERVAL", "0s"),
        ]));

        let Err(ConfigError::Invalid(problems)) = result else {
            panic!("expected a refusal, got {result:?}");
        };
        let keys: Vec<&str> = problems.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["decoder_gid", "decoder_alive_interval"]);
    }

    #[test]
    fn a_watchdog_not_above_the_alive_interval_and_a_relative_scratch_root_are_refused() {
        let result = RunnerConfig::load(&sources(&[
            ("SUNNYCLOUD_ENVIRONMENT", "development"),
            ("SUNNYCLOUD_DECODER_ALIVE_INTERVAL", "5s"),
            ("SUNNYCLOUD_DECODER_WATCHDOG", "5s"),
            ("SUNNYCLOUD_DECODER_SCRATCH_ROOT", "scratch"),
        ]));

        let Err(ConfigError::Invalid(problems)) = result else {
            panic!("expected a refusal, got {result:?}");
        };
        let keys: Vec<&str> = problems.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["decoder_watchdog", "decoder_scratch_root"]);
    }

    #[test]
    fn the_scratch_root_and_the_watchdog_default_to_the_documented_values() {
        let config = RunnerConfig::load(&sources(&[])).expect("defaults are valid");

        assert_eq!(config.scratch_root, PathBuf::from("/scratch"));
        assert_eq!(config.watchdog, Duration::from_secs(20));
        assert_eq!(config.write_timeout, Duration::from_secs(10));
    }

    #[test]
    fn nvenc_is_off_by_default_on_only_for_the_value_on_and_anything_else_is_refused() {
        // Arrange
        let other_value = [
            ("SUNNYCLOUD_ENVIRONMENT", "development"),
            ("SUNNYCLOUD_NVENC", "yes"),
        ];

        // Act
        let default = RunnerConfig::load(&sources(&[])).expect("defaults are valid");
        let on = RunnerConfig::load(&sources(&[("SUNNYCLOUD_NVENC", "on")])).expect("on is valid");
        let other = RunnerConfig::load(&sources(&other_value));

        // Assert
        assert!(!default.nvenc);
        assert!(on.nvenc);
        let Err(ConfigError::Invalid(problems)) = other else {
            panic!("expected a refusal, got {other:?}");
        };
        let keys: Vec<&str> = problems.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["nvenc"]);
    }

    #[test]
    fn a_zero_cpu_memory_or_output_ceiling_is_refused_by_the_table_in_every_environment() {
        let keys = [
            ("photo_cpu", "1", "1024"),
            ("photo_memory", "1B", "1TiB"),
            ("video_cpu", "1", "1024"),
            ("video_memory", "1B", "1TiB"),
            ("decoder_max_output_photo", "1B", "1TiB"),
            ("decoder_max_output_video", "1B", "1TiB"),
        ];
        for environment in ["development", "test", "production"] {
            for (key, min, max) in keys {
                // Arrange
                let name = format!("SUNNYCLOUD_{}", key.to_ascii_uppercase());
                let vars = [
                    ("SUNNYCLOUD_ENVIRONMENT", environment),
                    (name.as_str(), "0"),
                ];

                // Act
                let result = RunnerConfig::load(&sources(&vars));

                // Assert
                let reason = Reason::OutOfRange {
                    min: min.into(),
                    max: max.into(),
                };
                let Err(ConfigError::Invalid(problems)) = result else {
                    panic!("{key} in {environment}: expected a refusal, got {result:?}");
                };
                assert_eq!(problems, [KeyProblem::new(key, reason)], "{environment}");
            }
        }
    }

    #[test]
    fn a_zero_job_timeout_is_refused_by_the_runner_where_the_table_floor_does_not_bind() {
        // Arrange
        let vars = [
            ("SUNNYCLOUD_ENVIRONMENT", "development"),
            ("SUNNYCLOUD_PHOTO_JOB_TIMEOUT", "0s"),
            ("SUNNYCLOUD_VIDEO_JOB_TIMEOUT", "0s"),
        ];

        // Act
        let result = RunnerConfig::load(&sources(&vars));

        // Assert
        let Err(ConfigError::Invalid(problems)) = result else {
            panic!("expected a refusal, got {result:?}");
        };
        let keys: Vec<&str> = problems.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["photo_job_timeout", "video_job_timeout"]);
    }
}
