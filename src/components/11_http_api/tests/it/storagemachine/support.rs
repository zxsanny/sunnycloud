use std::net::SocketAddr;
use std::sync::Arc;

use sunnycloud_http_api::{ApiServices, HttpServer};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::auth::support::{ScriptedAuthenticator, ScriptedWorkerAuth};
use crate::harness::storage_machines::{ScriptedMachineAuth, storage_machine_services};
use crate::harness::{EVENT_BOUND, Script, default_config, new_metrics, stub_services};
use crate::worker::support::{Reply, send};

pub const BLOB: &str = "00000000-0000-4000-8000-0000000000b1";

pub struct Stack {
    pub public: SocketAddr,
    pub script: Script,
    pub machine_auth: Arc<ScriptedMachineAuth>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Stack {
    pub async fn start() -> Stack {
        let script = Script::default();
        let machine_auth = Arc::new(ScriptedMachineAuth::default());
        let services = ApiServices {
            authenticator: Arc::new(ScriptedAuthenticator::default()),
            worker_auth: Arc::new(ScriptedWorkerAuth::default()),
            storage_machines: storage_machine_services(&script, Arc::clone(&machine_auth)),
            ..stub_services(&script, new_metrics())
        };
        let server = HttpServer::new(services, default_config()).expect("server builds");
        let bound = server.bind().await.expect("listeners bind");
        let public = bound.public_addr();
        let (stop, signal) = oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            bound
                .serve(async move {
                    signal.await.ok();
                })
                .await
                .expect("serve returns");
        });
        Stack {
            public,
            script,
            machine_auth,
            stop,
            task,
        }
    }

    pub async fn stop(self) {
        self.stop.send(()).expect("server is running");
        tokio::time::timeout(EVENT_BOUND, self.task)
            .await
            .expect("serve returns after the signal")
            .expect("serve does not panic");
    }

    pub async fn call(
        &self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Reply {
        send(self.public, method, path, headers, body).await
    }

    pub async fn as_token(&self, token: &str, method: &str, path: &str, body: &[u8]) -> Reply {
        let bearer = format!("Bearer {token}");
        self.call(method, path, &[("authorization", bearer.as_str())], body)
            .await
    }
}

/// Every operation of a lent computer as (method, path, a body that would be valid).
pub fn operations() -> Vec<(&'static str, String, &'static [u8])> {
    let tree = "/api/v1/storage-machine";
    vec![
        (
            "POST",
            format!("{tree}/work-orders"),
            br#"{"limit_bytes":10,"used_bytes":1,"free_bytes":9}"#,
        ),
        ("GET", format!("{tree}/stored-blobs/{BLOB}"), b""),
        ("POST", format!("{tree}/held-copies"), br#"{"files":[]}"#),
        ("POST", format!("{tree}/lost-copies"), br#"{"blob_ids":[]}"#),
        (
            "POST",
            format!("{tree}/erased-copies"),
            br#"{"blob_ids":[]}"#,
        ),
        ("POST", format!("{tree}/answers"), br#"{"answers":[]}"#),
        (
            "PUT",
            format!("{tree}/repair-offers/{BLOB}/pieces/0?stored_len=3"),
            b"abc",
        ),
        ("GET", format!("{tree}/reading-channel"), b""),
        ("POST", format!("{tree}/full-erasures"), b"{}"),
    ]
}
