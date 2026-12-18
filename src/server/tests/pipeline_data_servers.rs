//! AZ-4521, the one component test of the data server step (AC-4, AC-6, AC-7, AC-8): the real `sunnycloud` binary
//! as the main server on PostgreSQL 18 and a blob volume, and two data servers built by the server crate's own
//! composition (`DataServerMachine`) from their own settings and folders, joined with join codes from the admin
//! routes and talking to the main server over HTTP.
//!
//! What runs PostgreSQL's own programs (D26) is the one part given here instead: the standby reports itself
//! streaming and caught up, the dated copies keep nothing, and the replica the steps read is the main database
//! itself, as the API role (a standby holds the same rows). Replication is proved by `21/tests/replication` and the
//! real-host check of AZ-4518; dated copies by AZ-4519's tests.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use contracts::{CopyStatusItem, DataServerRun, DataServerRunError, async_trait};
use pipeline_support::{Pipeline, WITHIN};
use sc_clock::{Clock, SystemClock, Timestamp};
use sc_config::ConfigSources;
use serde_json::{Value, json};
use serve_support::http::call;
use sunnycloud_data_server::{
    DataServerRole, DatedCopyError, DatedCopyPorts, LocalStandby, SlotProbe, StandbyError,
    StandbyPorts, StandbySample, enrol,
};
use sunnycloud_server::root::{DataServerMachine, LocalDatabase};
use sunnycloud_server::{ConfigCheck, KeyGroup, load_scoped};
use tempfile::TempDir;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const BOUND: Duration = Duration::from_secs(120);

fn deadline() -> Instant {
    Instant::now() + BOUND
}

/// The standby of a data server whose copy streams and is caught up.
struct Streaming(Arc<dyn Clock>);

#[async_trait]
impl StandbyPorts for Streaming {
    async fn local(&self) -> LocalStandby {
        LocalStandby {
            has_copy: true,
            running: true,
            sample: Some(StandbySample {
                streaming: true,
                last_message_at: Some(self.0.now_utc()),
                main_end: Some(0),
                replayed: Some(0),
            }),
        }
    }
    async fn slot(&self) -> SlotProbe {
        SlotProbe::Present
    }
    async fn base_copy(&self) -> Result<(), StandbyError> {
        Ok(())
    }
    async fn start(&self) -> Result<(), StandbyError> {
        Ok(())
    }
    async fn shutdown(&self) -> Result<(), StandbyError> {
        Ok(())
    }
}

/// Dated copies that keep nothing.
struct NoDatedCopies;

#[async_trait]
impl DatedCopyPorts for NoDatedCopies {
    async fn list(&self) -> Result<Vec<Timestamp>, DatedCopyError> {
        Ok(Vec::new())
    }
    async fn take(&self, _at: Timestamp) -> Result<(), DatedCopyError> {
        Ok(())
    }
    async fn remove(&self, _at: Timestamp) -> Result<(), DatedCopyError> {
        Ok(())
    }
}

/// One data server: its folders and, while it runs, its role and loop.
struct DataServer {
    folder: TempDir,
    tunnel_port: u16,
    machine: Arc<DataServerMachine>,
    id: Uuid,
    role: Option<Arc<DataServerRole>>,
    stop: CancellationToken,
    task: Option<JoinHandle<Result<(), DataServerRunError>>>,
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    listener.local_addr().expect("address").port()
}

/// The data server's machine from its settings, as `data-server run` builds it.
fn machine(pipeline: &Pipeline, folder: &Path, tunnel_port: u16) -> Arc<DataServerMachine> {
    let mut env = std::collections::BTreeMap::new();
    for (key, value) in [
        (
            "DATA_SERVER_MAIN_URL",
            format!("http://{}", pipeline.stack.ports.public),
        ),
        (
            "DATA_SERVER_ROOT",
            folder.join("state").display().to_string(),
        ),
        ("BLOB_ROOT", folder.join("volume").display().to_string()),
        ("DATA_SERVER_TICK", "200ms".to_owned()),
        ("DATA_SERVER_TUNNEL_PORT", tunnel_port.to_string()),
    ] {
        env.insert(format!("SUNNYCLOUD_{key}"), value);
    }
    let sources = ConfigSources {
        env,
        ..ConfigSources::default()
    };
    let keys = ConfigCheck::Services(&[KeyGroup::DataServer, KeyGroup::BlobVolume]).keys();
    let settings = load_scoped(&sources, &keys).expect("the data server's settings");
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
    Arc::new(DataServerMachine::from_settings(&settings, clock).expect("the data server's machine"))
}

impl DataServer {
    fn new(pipeline: &Pipeline) -> DataServer {
        let folder = TempDir::new().expect("data server folder");
        std::fs::create_dir_all(folder.path().join("volume")).expect("volume");
        let tunnel_port = free_port();
        let machine = machine(pipeline, folder.path(), tunnel_port);
        DataServer {
            folder,
            tunnel_port,
            machine,
            id: Uuid::nil(),
            role: None,
            stop: CancellationToken::new(),
            task: None,
        }
    }

    /// The setup's hand-over: the join code in its file.
    fn leave_join_code(&self, code: &str) {
        let file = self.machine.config.join_code_file();
        std::fs::create_dir_all(file.parent().expect("root")).expect("root folder");
        std::fs::write(file, code).expect("join code file");
    }

    /// `data-server run`'s start: enrol, build the role, run the loop.
    async fn start(&mut self, pipeline: &Pipeline) {
        let roots = self.machine.enrolment_roots();
        let roots: Vec<&Path> = roots.iter().map(PathBuf::as_path).collect();
        self.id = enrol(
            &self.machine.credentials,
            &self.machine.link,
            &self.machine.config.join_code_file(),
            &roots,
        )
        .await
        .expect("enrolled");
        let clock: Arc<dyn Clock> = Arc::new(SystemClock::new());
        let local = LocalDatabase {
            standby: Arc::new(Streaming(clock)),
            dated: Arc::new(NoDatedCopies),
            replica: pipeline.stack.root.db.api().await,
        };
        let role = Arc::new(
            self.machine
                .role_with(self.id, local)
                .await
                .expect("the data server's role"),
        );
        self.stop = CancellationToken::new();
        let stop = self.stop.clone();
        let running = Arc::clone(&role);
        self.task = Some(tokio::spawn(async move {
            running.run(stop.cancelled_owned()).await
        }));
        self.role = Some(role);
    }

    /// Stops the loop as SIGTERM would, and builds the machine again from the same folders.
    async fn restart(&mut self, pipeline: &Pipeline) {
        self.stop.cancel();
        let ended = self.task.take().expect("running").await.expect("joined");
        assert!(ended.is_ok(), "{ended:?}");
        self.machine = machine(pipeline, self.folder.path(), self.tunnel_port);
        self.start(pipeline).await;
    }

    async fn status(&self) -> Option<CopyStatusItem> {
        let role = self.role.as_ref()?;
        role.status().await.ok()?.into_iter().next()
    }

    /// Nothing missing and figures taken (AC-6).
    async fn caught_up(&self) -> bool {
        self.status().await.is_some_and(|status| {
            status.files_missing == Some(0) && status.bytes_missing == Some(0)
        })
    }

    fn blob_file(&self, blob: Uuid) -> PathBuf {
        let text = blob.to_string();
        self.folder
            .path()
            .join("volume")
            .join("blobs")
            .join(&text[0..2])
            .join(&text[2..4])
            .join(&text)
    }

    fn holds(&self, pipeline: &Pipeline, blob: Uuid) -> bool {
        match (
            std::fs::read(self.blob_file(blob)),
            std::fs::read(pipeline.blob_file(blob)),
        ) {
            (Ok(copy), Ok(main)) => copy == main,
            _ => false,
        }
    }

    /// The blob files the volume holds, staging files apart.
    fn held(&self) -> BTreeSet<Uuid> {
        let mut held = BTreeSet::new();
        let blobs = self.folder.path().join("volume").join("blobs");
        for first in std::fs::read_dir(&blobs).into_iter().flatten().flatten() {
            for second in std::fs::read_dir(first.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                for file in std::fs::read_dir(second.path())
                    .into_iter()
                    .flatten()
                    .flatten()
                {
                    if let Some(id) = file
                        .file_name()
                        .to_str()
                        .and_then(|name| Uuid::parse_str(name).ok())
                    {
                        held.insert(id);
                    }
                }
            }
        }
        held
    }

    async fn ended(&mut self) -> Option<Result<(), DataServerRunError>> {
        let task = self.task.as_ref()?;
        if !task.is_finished() {
            return None;
        }
        Some(self.task.take()?.await.expect("joined"))
    }

    async fn finish(mut self) {
        self.stop.cancel();
        if let Some(task) = self.task.take() {
            let _ended = task.await;
        }
    }
}

/// `POST /api/v1/admin/data-servers` as the admin: the id and the join code. The session's role is cached for up to
/// `session_cache_ttl`, so the first calls after the promotion may be refused.
async fn add(pipeline: &Pipeline, name: &str) -> (Uuid, String) {
    let body = serde_json::to_vec(&json!({ "name": name })).expect("body");
    let mut added: Option<Value> = None;
    pipeline
        .poll(
            "the admin could not add a data server",
            deadline(),
            async || {
                let answer = call(
                    pipeline.stack.ports.public,
                    "POST",
                    "/api/v1/admin/data-servers",
                    &pipeline.account.token,
                    &[("Content-Type", "application/json".to_owned())],
                    &body,
                );
                if answer.status == 201 || answer.status == 200 {
                    added = Some(answer.json());
                    return true;
                }
                false
            },
        )
        .await;
    let added = added.expect("added");
    let id = Uuid::parse_str(added["id"].as_str().expect("id")).expect("uuid");
    (
        id,
        added["join_code"].as_str().expect("join code").to_owned(),
    )
}

fn revoke(pipeline: &Pipeline, id: Uuid) {
    let answer = call(
        pipeline.stack.ports.public,
        "DELETE",
        &format!("/api/v1/admin/data-servers/{id}"),
        &pipeline.account.token,
        &[],
        &[],
    );
    assert!(answer.status < 300, "{answer:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_data_servers_join_copy_repair_survive_a_revoke_and_restarts() {
    // Arrange: a main server with an admin and two data servers added on the admin routes.
    let repairs = TempDir::new().expect("the main server's repair staging folder");
    let repair_root = repairs.path().display().to_string();
    let mut pipeline = Pipeline::start(&[
        ("scrub_interval", "1h"),
        ("data_server_repair_root", repair_root.as_str()),
    ])
    .await;
    pipeline.make_admin().await;
    let docs = pipeline.folder("docs");
    let (first_id, first_code) = add(&pipeline, "first").await;
    let (second_id, second_code) = add(&pipeline, "second").await;
    let mut first = DataServer::new(&pipeline);
    let mut second = DataServer::new(&pipeline);

    // Act, AC-4: each starts with its own code; a used code is refused.
    first.leave_join_code(&first_code);
    first.start(&pipeline).await;
    let reused = second.machine.link.join(&first_code).await;
    second.leave_join_code(&second_code);
    second.start(&pipeline).await;

    // Assert, AC-4
    assert!(
        matches!(reused, Err(DataServerRunError::JoinRefused)),
        "{reused:?}"
    );
    assert_eq!((first.id, second.id), (first_id, second_id));
    assert!(
        !first.machine.config.join_code_file().exists(),
        "the used code is removed"
    );

    // Act, AC-6: a committed file is copied by both, then damaged on the main side and repaired.
    let file = pipeline.small(docs, "one.bin", 70_000, 1).await;
    pipeline
        .poll(
            "both data servers did not copy the file",
            deadline(),
            async || {
                first.holds(&pipeline, file.blob)
                    && second.holds(&pipeline, file.blob)
                    && first.caught_up().await
                    && second.caught_up().await
            },
        )
        .await;
    let held = std::fs::read(first.blob_file(file.blob)).expect("the copy");
    pipeline.corrupt(file.blob);
    let scrub = pipeline.scrub_run(true);
    pipeline
        .poll(
            "the main server's file was not repaired",
            deadline(),
            async || {
                pipeline.unavailable_blobs().await.is_empty()
                    && std::fs::read(pipeline.blob_file(file.blob)).is_ok_and(|main| main == held)
            },
        )
        .await;

    // Assert, AC-6
    assert_eq!(scrub.code, Some(2), "{}", scrub.stderr);

    // Act, AC-7: the first is revoked; a new file reaches only the second.
    revoke(&pipeline, first.id);
    let mut revoked = None;
    pipeline
        .poll(
            "the revoked data server did not stop",
            deadline(),
            async || {
                revoked = first.ended().await;
                revoked.is_some()
            },
        )
        .await;
    let two = pipeline.small(docs, "two.bin", 50_000, 2).await;
    pipeline
        .poll(
            "the second data server did not copy the new file",
            deadline(),
            async || second.holds(&pipeline, two.blob) && second.caught_up().await,
        )
        .await;

    // Assert, AC-7
    assert!(
        matches!(revoked, Some(Err(DataServerRunError::Revoked))),
        "{revoked:?}"
    );
    assert!(
        !first.blob_file(two.blob).exists(),
        "the revoked one copies nothing more"
    );
    let refused = first.machine.link.key_bundle().await;
    assert!(refused.is_err(), "the revoked credential is refused");

    // Act, AC-8: a large file, the main server crashed and restarted, then the data server restarted mid-copy.
    let large = pipeline.large(docs, "big.bin", 2, 3).await;
    pipeline.server.crash();
    pipeline.server = pipeline.stack.spawn();
    pipeline.server.wait_ready(pipeline.stack.ports.ops, WITHIN);
    second.restart(&pipeline).await;
    pipeline
        .poll(
            "the large file was not copied after the restarts",
            deadline(),
            async || second.holds(&pipeline, large.blob) && second.caught_up().await,
        )
        .await;

    // Assert, AC-8: each file held exactly once, nothing missing.
    let expected: BTreeSet<Uuid> = [file.blob, two.blob, large.blob].into_iter().collect();
    assert_eq!(second.held(), expected);
    let status = second.status().await.expect("status");
    assert_eq!(
        (status.files_missing, status.bytes_missing),
        (Some(0), Some(0))
    );
    let missing = second
        .role
        .as_ref()
        .expect("running")
        .missing()
        .await
        .expect("the completeness check");
    assert_eq!(missing, Vec::new(), "AZ-4517 AC-5: nothing missing");
    first.finish().await;
    second.finish().await;
    // The revoke drops its replication slot, which the PostgreSQL cluster of the test run shares.
    revoke(&pipeline, second_id);
    pipeline.finish().await;
}
