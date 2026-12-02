//! `healthcheck` through the real binary: it probes the ops address `serve` binds (AZ-4449), so a listener on
//! another port never answers for it.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

const READY: &str = "HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// A listener on a free loopback port that answers every request with 200 until the test process ends.
fn ready_listener() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("address");
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut head = [0u8; 512];
            if stream.read(&mut head).is_ok() {
                drop(stream.write_all(READY.as_bytes()));
            }
        }
    });
    addr
}

/// A loopback port nothing listens on.
fn closed_addr() -> SocketAddr {
    TcpListener::bind("127.0.0.1:0")
        .expect("bind")
        .local_addr()
        .expect("address")
}

fn healthcheck(ops_addr: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_sunnycloud"))
        .arg("healthcheck")
        .env_clear()
        .env("SUNNYCLOUD_OPS_ADDR", ops_addr)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    // The probe ends by itself; a hang is a failure, not a wait.
    for _ in 0..1200 {
        if child.try_wait().expect("poll the child").is_some() {
            return child.wait_with_output().expect("output");
        }
        thread::sleep(Duration::from_millis(50));
    }
    child.kill().expect("kill the hung probe");
    panic!("healthcheck did not end within 60 s");
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8")
}

#[test]
fn a_ready_api_on_the_configured_address_passes() {
    // Arrange
    let api = ready_listener();

    // Act
    let output = healthcheck(&api.to_string());

    // Assert
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}

#[test]
fn a_wildcard_host_is_probed_on_loopback() {
    // Arrange
    let api = ready_listener();

    // Act
    let output = healthcheck(&format!("0.0.0.0:{}", api.port()));

    // Assert
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
}

#[test]
fn another_listener_never_answers_for_the_configured_address() {
    // Arrange: the api is down on its port while a different process answers 200 on another one.
    let _other_process = ready_listener();
    let api_down = closed_addr();

    // Act
    let output = healthcheck(&api_down.to_string());

    // Assert
    assert_eq!(output.status.code(), Some(2), "{}", text(&output.stderr));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("cannot connect"), "{stderr}");
    assert!(stderr.contains(&api_down.to_string()), "{stderr}");
}

#[test]
fn an_address_serve_would_refuse_is_a_configuration_error() {
    // Act
    let output = healthcheck(":9091");

    // Assert
    assert_eq!(output.status.code(), Some(3), "{}", text(&output.stderr));
    assert!(
        text(&output.stderr).contains("ops_addr"),
        "{}",
        text(&output.stderr)
    );
}
