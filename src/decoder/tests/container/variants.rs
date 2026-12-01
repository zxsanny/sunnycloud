//! AC-1 (production flags before any case) and AC-2 (the stubs exist only in the test variant).

use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::decoder::{Decoder, Flavor, release_image, stub_image};
use crate::docker::docker_ok;
use crate::flags::{PIDS_LIMIT, assert_production_flags};
use crate::host::seccomp_profile;
use crate::refs::record;

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn ac_1_both_decoders_start_with_the_production_flags() {
    for flavor in [Flavor::Interactive, Flavor::General] {
        // `start` inspects the container against the flags and panics on a mismatch.
        let decoder = Decoder::start(&release_image(), flavor, &[]);

        decoder.finish();
    }
}

fn check_image(image: &str) -> (bool, String) {
    let script =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/ci/check-decoder-image.sh");
    let output = Command::new(script)
        .arg(image)
        .output()
        .expect("run check-decoder-image.sh");
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

fn files_of(image: &str) -> String {
    let script = "for f in /opt/media/bin/*.real /usr/local/bin/decoder-test-stub; do [ -e \"$f\" ] && echo \"$f\"; done; true";
    docker_ok(&[
        "run",
        "--rm",
        "--network",
        "none",
        "--entrypoint",
        "sh",
        image,
        "-c",
        script,
    ])
}

#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn ac_2_the_release_image_has_no_stub_and_the_variant_has_it() {
    let (release_passes, release_log) = check_image(&release_image());
    let (variant_passes, variant_log) = check_image(&stub_image());

    // The `no-test-hooks` property of check-decoder-image.sh is the one proof for the release image.
    assert!(
        release_passes,
        "the release image fails its image checks:\n{release_log}"
    );
    assert!(
        files_of(&release_image()).is_empty(),
        "stub files in the release image"
    );
    assert!(
        !variant_passes,
        "the test variant passes the release checks:\n{variant_log}"
    );
    assert!(
        variant_log.contains("FAIL no-test-hooks"),
        "the variant must fail the no-test-hooks property:\n{variant_log}"
    );
    let stubs = files_of(&stub_image());
    for file in [
        "/opt/media/bin/ffmpeg.real",
        "/opt/media/bin/ffprobe.real",
        "/opt/media/bin/vips.real",
        "/opt/media/bin/vipsheader.real",
        "/opt/media/bin/vipsthumbnail.real",
        "/usr/local/bin/decoder-test-stub",
    ] {
        assert!(
            stubs.lines().any(|line| line == file),
            "the variant lacks {file}: {stubs}"
        );
    }
    let label = docker_ok(&[
        "image",
        "inspect",
        "--format",
        "{{index .Config.Labels \"org.sunnycloud.variant\"}}",
        &stub_image(),
    ]);
    assert_eq!(label, "test-stubs");
}

/// The inspection must fail on a container that lacks a flag: a container made without a read-only root and
/// without the seccomp profile is refused, naming both.
#[test]
#[ignore = "needs DECODER_IMAGE and docker"]
fn ac_1_a_container_without_the_production_flags_is_refused() {
    let name = format!("sc-h3-seeded-{}", std::process::id());
    let memory = (2_u64 << 30).to_string();
    docker_ok(&[
        "create",
        "--name",
        &name,
        "--label",
        "sunnycloud-suite=h3",
        "--network",
        "none",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges:true",
        "--init",
        "--restart",
        "unless-stopped",
        "--pids-limit",
        "512",
        "--cpus",
        "2",
        "--memory",
        &memory,
        "--memory-swap",
        &memory,
        "--user",
        "10003:10003",
        &release_image(),
    ]);

    let refused =
        std::panic::catch_unwind(|| assert_production_flags(&name, "interactive", 2, 2 << 30));
    docker_ok(&["rm", "--force", &name]);

    let payload = refused.expect_err("a container without the flags passed the inspection");
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    assert!(
        message.contains("AC-1") && message.contains("read-only") && message.contains("seccomp"),
        "{message}"
    );
}

/// The decoder services of a Compose file as `docker compose config` renders them (anchors merged,
/// defaults filled in). `E2E_SECRETS_DIR` only satisfies the interpolation of the test stack's
/// secret paths; nothing is started.
fn compose_services(file: &Path, profile: Option<&str>) -> Value {
    let mut command = Command::new("docker");
    command.arg("compose").arg("--file").arg(file);
    if let Some(profile) = profile {
        command.args(["--profile", profile]);
    }
    let output = command
        .args(["config", "--format", "json"])
        .env("E2E_SECRETS_DIR", "/nonexistent")
        .output()
        .expect("run docker compose config");
    assert!(
        output.status.success(),
        "docker compose config of {}: {}",
        file.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let rendered: Value = serde_json::from_slice(&output.stdout).expect("compose config json");
    rendered["services"].clone()
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// The flagged concern of AZ-3865: the decoder services of the test stack (`tests/compose.test.yml`,
/// E-31) and of the dev stack carry the decoder seccomp profile and the isolation flags that the
/// harness starts its own containers with, and `restart: unless-stopped`, which restarts a runner that
/// exited after a hostile-class outcome (AZ-4427). The general decoder's CPU count differs from the
/// harness; it is recorded here, not asserted, and is an open finding of AZ-3865.
#[test]
#[ignore = "needs docker compose"]
fn ac_1_the_compose_decoder_services_carry_the_seccomp_profile_and_the_isolation_flags() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut recorded = Vec::new();
    for (file, profile) in [
        ("tests/compose.test.yml", Some("core")),
        ("deploy/compose/compose.dev.yml", None),
    ] {
        let path = root.join(file);
        let services = compose_services(&path, profile);
        for (service, cpus, memory) in [
            ("decoder-interactive", Some(2.0), 2_u64 << 30),
            ("decoder-general", None, 4 << 30),
        ] {
            let flags = &services[service];
            let label = format!("{file} {service}");
            let options: Vec<&str> = flags["security_opt"]
                .as_array()
                .map(|all| all.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let seccomp = options
                .iter()
                .find_map(|option| option.strip_prefix("seccomp="))
                .and_then(|relative| path.parent()?.join(relative).canonicalize().ok());

            assert_eq!(flags["network_mode"], "none", "{label}");
            assert_eq!(flags["read_only"], true, "{label}");
            assert_eq!(flags["cap_drop"], serde_json::json!(["ALL"]), "{label}");
            assert!(
                flags["cap_add"].is_null() && flags["privileged"].is_null(),
                "{label}"
            );
            assert!(
                options.contains(&"no-new-privileges:true"),
                "{label}: {options:?}"
            );
            assert_eq!(seccomp, Some(seccomp_profile()), "{label}: {options:?}");
            assert_eq!(flags["init"], true, "{label}");
            assert_eq!(flags["restart"], "unless-stopped", "{label}");
            assert_eq!(flags["pids_limit"].as_u64(), Some(PIDS_LIMIT), "{label}");
            assert_eq!(flags["user"], "10003:10003", "{label}");
            assert_eq!(number(&flags["mem_limit"]), Some(memory as f64), "{label}");
            assert_eq!(
                number(&flags["memswap_limit"]),
                Some(memory as f64),
                "{label}"
            );
            if let Some(cpus) = cpus {
                assert_eq!(number(&flags["cpus"]), Some(cpus), "{label}");
            }
            recorded.push(format!(
                "{label}: restart {}, cpus {} (the spec: {})",
                flags["restart"],
                flags["cpus"],
                if service == "decoder-general" { 4 } else { 2 }
            ));
        }
    }
    record("AC-1 compose", &recorded.join("; "));
}
