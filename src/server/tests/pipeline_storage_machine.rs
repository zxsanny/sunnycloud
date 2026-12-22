//! AZ-4743 and AZ-4742 end to end: the real binary as the main server and, as a second process, as the program on a
//! member's computer, joined with a code from the Account page's route and talking to the server over HTTP.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use pipeline_support::Pipeline;
use serde_json::{Value, json};
use serve_support::http::{Response, call};
use tempfile::TempDir;

const BOUND: Duration = Duration::from_secs(120);

fn session(pipeline: &Pipeline, method: &str, path: &str, body: Option<Value>) -> Response {
    let body = body.map(|body| body.to_string()).unwrap_or_default();
    let json = [("Content-Type", "application/json".to_owned())];
    call(
        pipeline.stack.ports.public,
        method,
        path,
        &pipeline.account.token,
        if body.is_empty() { &[] } else { &json },
        body.as_bytes(),
    )
}

/// Runs the program over `folder` for a moment and stops it as a shutdown does; each run is a restart.
async fn run_a_while(pipeline: &Pipeline, folder: &Path) {
    let mut program = Command::new(env!("CARGO_BIN_EXE_sunnycloud"))
        .args(["storage-machine", "run"])
        .env_clear()
        .env(
            "SUNNYCLOUD_STORAGE_MACHINE_SERVER_URL",
            format!("http://{}", pipeline.stack.ports.public),
        )
        .env("SUNNYCLOUD_STORAGE_MACHINE_ROOT", folder)
        .env("SUNNYCLOUD_STORAGE_MACHINE_LIMIT", "1GiB")
        .env("SUNNYCLOUD_STORAGE_MACHINE_FREE_FLOOR", "0B")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the program starts");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let early = program.try_wait().expect("the program's state");
    assert!(early.is_none(), "the program ended by itself: {early:?}");
    let asked = Command::new("kill")
        .args(["-TERM", &program.id().to_string()])
        .status()
        .expect("kill");
    assert!(asked.success(), "asked to stop");
    let ended = tokio::task::spawn_blocking(move || program.wait())
        .await
        .expect("joined")
        .expect("stopped");
    assert!(ended.success(), "{ended:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_members_computer_joins_keeps_proves_and_after_its_removal_erases_a_copy() {
    // Arrange
    let pipeline = Pipeline::start(&[("lent_copies_interval", "200ms")]).await;
    pipeline.make_admin().await;
    let docs = pipeline.folder("docs");
    let file = pipeline.small(docs, "one.bin", 70_000, 1).await;
    let folder = TempDir::new().expect("the lent folder");
    let person = pipeline.account.id;
    let permission = format!("/api/v1/admin/users/{person}/storage-lending");
    pipeline
        .poll(
            "the admin could not let the person lend",
            Instant::now() + BOUND,
            async || {
                let allow = json!({"may_lend": true});
                session(&pipeline, "PUT", &permission, Some(allow)).status == 204
            },
        )
        .await;
    let name = json!({"name": "nas"});
    let added = session(&pipeline, "POST", "/api/v1/storage-machines", Some(name)).json();
    let code = added["join_code"].as_str().expect("a code");
    std::fs::write(folder.path().join("join-code"), code).expect("the code is left");

    // Act
    let machine = async || {
        run_a_while(&pipeline, folder.path()).await;
        session(&pipeline, "GET", "/api/v1/storage-machines", None).json()["items"][0].clone()
    };
    pipeline
        .poll(
            "the file was not kept and proven",
            Instant::now() + BOUND,
            async || machine().await["proven_files"] == 1,
        )
        .await;
    let blob = file.blob.to_string();
    let copy = folder
        .path()
        .join("files")
        .join(&blob[blob.len() - 2..])
        .join(&blob);
    let same = std::fs::read(&copy).expect("the copy")
        == std::fs::read(pipeline.blob_file(file.blob)).expect("the stored file");
    let one = format!(
        "/api/v1/storage-machines/{}",
        added["id"].as_str().expect("id")
    );
    let removed = session(&pipeline, "DELETE", &one, None).status;
    pipeline
        .poll(
            "the removed computer did not erase its copy",
            Instant::now() + BOUND,
            async || {
                run_a_while(&pipeline, folder.path()).await;
                !copy.exists() && !folder.path().join("token").exists()
            },
        )
        .await;

    // Assert
    assert!(same, "the copy is the stored file, byte for byte");
    assert!(!folder.path().join("join-code").exists());
    assert_eq!(removed, 204);
    pipeline.finish().await;
}
