use std::net::SocketAddr;
use std::sync::Arc;

use contracts::ByteStream;
use hyper::body::Bytes;
use sunnycloud_http_api::{ApiServices, BoundServer, HttpServer};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use crate::auth::support::{ScriptedAuthenticator, ScriptedWorkerAuth};
use crate::harness::data_servers::{
    DATA_SERVER_TOKEN, ScriptedDataServerAuth, data_server_services,
};
use crate::harness::{EVENT_BOUND, Script, default_config, new_metrics, stub_services};
use crate::worker::support::{Chunk, Reply, send};

pub use crate::harness::data_servers::{
    DATA_SERVER_ID, FAULT_TOKEN, ROTATED_TOKEN, ROTATING_TOKEN,
};

/// The whole server over the doubles: 01, 08 and 21's authenticators scripted, the data server ports recording.
pub struct Stack {
    pub public: SocketAddr,
    pub internal: SocketAddr,
    pub script: Script,
    pub data_server_auth: Arc<ScriptedDataServerAuth>,
    pub member_auth: Arc<ScriptedAuthenticator>,
    pub worker_auth: Arc<ScriptedWorkerAuth>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Stack {
    /// A server with the data server ports wired.
    pub async fn start() -> Stack {
        Stack::build(true).await
    }

    /// A server whose composition wired no data server (`HttpServer::with_data_servers` never called).
    pub async fn start_unwired() -> Stack {
        Stack::build(false).await
    }

    async fn build(wired: bool) -> Stack {
        let script = Script::default();
        let data_server_auth = Arc::new(ScriptedDataServerAuth::default());
        let member_auth = Arc::new(ScriptedAuthenticator::default());
        let worker_auth = Arc::new(ScriptedWorkerAuth::default());
        let services = ApiServices {
            authenticator: member_auth.clone(),
            worker_auth: worker_auth.clone(),
            ..stub_services(&script, new_metrics())
        };
        let mut server = HttpServer::new(services, default_config()).expect("server builds");
        if wired {
            server = server
                .with_data_servers(data_server_services(&script, Arc::clone(&data_server_auth)));
        }
        let bound: BoundServer = server.bind().await.expect("listeners bind");
        let (public, internal) = (bound.public_addr(), bound.internal_addr());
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
            internal,
            script,
            data_server_auth,
            member_auth,
            worker_auth,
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

    /// A request on the public listener with `extra` headers and `body`.
    pub async fn call(
        &self,
        method: &str,
        path: &str,
        extra: &[(&str, &str)],
        body: &[u8],
    ) -> Reply {
        send(self.public, method, path, extra, body).await
    }

    /// A request as a data server makes it: the live token as bearer.
    pub async fn as_data_server(
        &self,
        method: &str,
        path: &str,
        extra: &[(&str, &str)],
        body: &[u8],
    ) -> Reply {
        self.as_token(DATA_SERVER_TOKEN, method, path, extra, body)
            .await
    }

    pub async fn as_token(
        &self,
        token: &str,
        method: &str,
        path: &str,
        extra: &[(&str, &str)],
        body: &[u8],
    ) -> Reply {
        let bearer = format!("Bearer {token}");
        let mut headers = vec![("authorization", bearer.as_str())];
        headers.extend_from_slice(extra);
        self.call(method, path, &headers, body).await
    }

    /// The port calls the recording stubs saw, in order.
    pub fn log(&self) -> Vec<String> {
        self.script.log()
    }

    /// Whether any port of 21 was called (the authenticator is not a port call here: it has its own record).
    pub fn ports_untouched(&self) -> bool {
        self.script.log().is_empty()
    }
}

/// A stored-bytes stream of one chunk, as 04's source would hand it.
pub fn stored_bytes(bytes: &'static [u8]) -> ByteStream {
    Box::pin(Chunk(Some(Bytes::from_static(bytes))))
}

pub const BLOB: &str = "00000000-0000-4000-8000-0000000000b1";

pub fn blob_uuid() -> uuid::Uuid {
    uuid::Uuid::parse_str(BLOB).expect("a uuid")
}
