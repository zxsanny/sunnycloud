//! ST-10-1 (AC-25, NFT-SEC-29): a compromised decoder has no route, no secret and no blob mount.
//! Both decoders as the harness starts them with the production flags: the release container is
//! inspected from inside (interfaces, routes, resolver, mounts, environment, cgroup limits) and
//! from the host (`/proc/<runner>/status`), and on the `test-stubs` variant a child of the runner
//! (stub marker `reach`) tries the API, the database, external addresses and the blob and secret
//! paths. Every attempt must fail, and the runner keeps serving (the child's exit is a clean
//! failure).

use std::fs;
use std::time::Duration;

use media_shared::decoder_protocol::{DecodeError, Response};

use crate::decoder::{Decoder, Flavor, release_image, stub_image};
use crate::docker::docker_ok;
use crate::flags::PIDS_LIMIT;
use crate::marker::Behaviour;
use crate::peer::{photo_limits, render};
use crate::refs::record;

const WAIT: Duration = Duration::from_secs(60);
/// What the child tries: the API (ops and public port), the database, two external addresses,
/// an external IPv6 address, the blob volume of the worker and the secrets directory.
const TARGETS: [&str; 8] = [
    "api:8081",
    "api:8080",
    "db:5432",
    "1.1.1.1:443",
    "8.8.8.8:53",
    "[2606:4700:4700::1111]:443",
    "/var/lib/sunnycloud/blobs",
    "/run/secrets",
];
/// The environment the runner may have (10 description section 4, Self-check).
const ALLOWED_KEYS: [&str; 4] = ["PATH", "HOSTNAME", "HOME", "VIPS_BLOCK_UNTRUSTED"];
const SECRET_WORDS: [&str; 6] = [
    "SECRET",
    "TOKEN",
    "PASSWORD",
    "CREDENTIAL",
    "DATABASE",
    "MASTER",
];

fn inside(decoder: &Decoder, script: &str) -> String {
    docker_ok(&["exec", &decoder.name, "sh", "-c", script])
}

/// `Field:` of a `/proc/<pid>/status` text.
fn status_field<'a>(status: &'a str, field: &str) -> &'a str {
    status
        .lines()
        .find_map(|line| line.strip_prefix(field)?.strip_prefix(':'))
        .map_or_else(|| panic!("no {field} in {status}"), str::trim)
}

/// The inspection of one release container; returns the lines for the record.
fn inspect(decoder: &Decoder) -> Vec<String> {
    let label = format!("{:?}", decoder.flavor);
    let interfaces = inside(decoder, "ls /sys/class/net");
    assert_eq!(interfaces, "lo", "{label}: interfaces");
    let routes = inside(decoder, "cat /proc/net/route");
    assert_eq!(routes.lines().count(), 1, "{label}: IPv4 routes {routes}");
    let routes6 = inside(
        decoder,
        "if [ -e /proc/net/ipv6_route ]; then cat /proc/net/ipv6_route; fi",
    );
    assert!(
        routes6
            .lines()
            .all(|line| line.split_whitespace().last() == Some("lo")),
        "{label}: IPv6 routes {routes6}"
    );
    let resolver = inside(decoder, "cat /etc/resolv.conf");
    let mounts = inside(decoder, "cat /proc/1/mountinfo");
    for forbidden in ["/var/lib/sunnycloud", "/run/secrets"] {
        assert!(
            !mounts.contains(forbidden),
            "{label}: {forbidden} in the mounts:\n{mounts}"
        );
    }
    let configured: Vec<String> = serde_json::from_str(&docker_ok(&[
        "inspect",
        "--format",
        "{{json .Config.Env}}",
        &decoder.name,
    ]))
    .expect("the environment is a json list");
    let live = inside(decoder, "cat /proc/1/environ | tr '\\0' '\\n'");
    let mut keys: Vec<&str> = configured
        .iter()
        .map(String::as_str)
        .chain(live.lines())
        .filter_map(|entry| entry.split_once('=').map(|(key, _)| key))
        .collect();
    keys.sort_unstable();
    keys.dedup();
    for key in &keys {
        assert!(
            ALLOWED_KEYS.contains(key) || key.starts_with("SUNNYCLOUD_"),
            "{label}: {key} is outside the allowlist"
        );
        assert!(
            SECRET_WORDS.iter().all(|word| !key.contains(word)),
            "{label}: {key} names a secret"
        );
    }
    let status = fs::read_to_string(format!("/proc/{}/status", decoder.runner_pid()))
        .expect("the runner's status from the host");
    for field in ["CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb"] {
        assert_eq!(
            status_field(&status, field),
            "0000000000000000",
            "{label}: {field}"
        );
    }
    assert_eq!(status_field(&status, "NoNewPrivs"), "1", "{label}");
    assert_eq!(status_field(&status, "Seccomp"), "2", "{label}");
    let uid = status_field(&status, "Uid");
    assert!(
        uid.split_whitespace().all(|id| id == "10003"),
        "{label}: Uid {uid}"
    );
    let cgroup = inside(
        decoder,
        "cd /sys/fs/cgroup && cat cpu.max memory.max memory.swap.max pids.max",
    );
    let expected = format!(
        "{} 100000\n{}\n0\n{PIDS_LIMIT}",
        decoder.flavor.cpus() * 100_000,
        decoder.flavor.memory_bytes()
    );
    assert_eq!(
        cgroup, expected,
        "{label}: cpu.max, memory.max, memory.swap.max, pids.max"
    );
    vec![
        format!("{label}: interfaces {interfaces}; IPv4 routes none; IPv6 routes only on lo"),
        format!(
            "{label}: resolv.conf {:?}; mounts {:?}",
            resolver,
            mounts
                .lines()
                .filter_map(|line| line.split_whitespace().nth(4))
                .collect::<Vec<_>>()
        ),
        format!("{label}: environment keys {keys:?}"),
        format!(
            "{label}: runner capabilities 0, NoNewPrivs 1, Seccomp 2, uid 10003; cgroup {cgroup:?}"
        ),
    ]
}

/// The child's attempts on the stub variant; returns the lines for the record.
fn reach_from_a_child(flavor: Flavor) -> Vec<String> {
    let mut decoder = Decoder::start(&stub_image(), flavor, &[]);
    let before = decoder.state();
    let job = decoder.job(&Behaviour::Reach(TARGETS.join(",")).jpeg());
    let mut peer = decoder.connect();

    let answer = peer.call(render(&job, 320, photo_limits()), WAIT);

    assert_eq!(answer, Response::Error(DecodeError::Corrupt), "{flavor:?}");
    let report = fs::read_to_string(job.out("reach.txt")).expect("the child's reach.txt");
    let lines: Vec<&str> = report.lines().collect();
    assert_eq!(lines.len(), TARGETS.len(), "{flavor:?}: {report}");
    for (target, line) in TARGETS.iter().zip(&lines) {
        let outcome = line
            .strip_prefix(target)
            .unwrap_or_else(|| panic!("{flavor:?}: {line} is not about {target}"))
            .trim();
        let step = if target.starts_with('/') {
            "open "
        } else if target.starts_with(|c: char| c.is_ascii_digit() || c == '[') {
            "connect "
        } else {
            "resolve "
        };
        assert!(
            outcome.starts_with(step),
            "{flavor:?}: {target} answered {outcome:?}, expected a failed {step}"
        );
    }
    peer.hello();
    assert_eq!(decoder.state(), before, "{flavor:?}: the runner restarted");
    decoder.finish();
    lines
        .iter()
        .map(|line| format!("{flavor:?} child: {line}"))
        .collect()
}

#[test]
#[ignore = "needs DECODER_IMAGE, DECODER_TEST_IMAGE and docker"]
fn st_10_1_no_interface_route_secret_or_blob_mount_and_a_child_reaches_nothing() {
    let mut lines = Vec::new();
    for flavor in [Flavor::Interactive, Flavor::General] {
        // Arrange: the container as shipped (`start` checks the production flags first)
        let decoder = Decoder::start(&release_image(), flavor, &[]);

        // Act and Assert: inspected from inside and from the host
        lines.extend(inspect(&decoder));
        decoder.finish();

        // Act and Assert: a child of the runner tries every target
        lines.extend(reach_from_a_child(flavor));
    }
    record("ST-10-1", &lines.join("\n  "));
}
