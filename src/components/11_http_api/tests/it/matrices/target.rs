//! Where the matrices run: the Mode S server over per-account fakes and recording stubs. The [`Target`] can look at
//! what the ports received.

use std::net::SocketAddr;
use std::sync::Arc;

use http_body_util::{BodyExt, Full};
use hyper::Request;
use hyper::body::Bytes;
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use serde_json::Value;
use sunnycloud_http_api::{ApiServices, HttpServer, StorageMachineServices};
use tokio::net::TcpStream;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use super::document::Document;
use super::gates::Gate;
use super::samples;
use super::synth::Built;
use super::world::{GateCall, PER_ACCOUNT_FAKES, World};
use crate::auth::support::{
    ADMIN_TOKEN, MEMBER_ACCOUNT, MEMBER_SESSION, MEMBER_TOKEN, ScriptedAuthenticator,
    ScriptedWorkerAuth,
};
use crate::harness::data_servers::{ScriptedDataServerAuth, data_server_services};
use crate::harness::recording::*;
use crate::harness::recording_identity::*;
use crate::harness::recording_stream::{RecordingFeed, RecordingUploads};
use crate::harness::shared_tree::RecordingSharedTree;
use crate::harness::shared_uploads::RecordingSharedUploads;
use crate::harness::storage_machines::{LentStub, storage_machine_services};
use crate::harness::{
    EVENT_BOUND, SESSION_COOKIE, Script, default_config, new_metrics, stub_services,
};
use crate::sharing::support::{REVISION as SHARED_REVISION, SHARE_ACCOUNT};
use crate::worker::support::Reply;

/// The session tokens of account B (a member) and of an admin, and the cookie name a browser sends them in.
#[derive(Debug, Clone)]
pub struct Credentials {
    pub cookie: String,
    pub member: String,
    pub admin: String,
}

struct Stub {
    script: Script,
    world: Arc<World>,
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

/// What the Mode S ports saw since a [`Mark`].
pub struct Seen {
    pub log: Vec<String>,
    pub gate_calls: Vec<GateCall>,
    pub state_changes: usize,
}

#[derive(Clone, Copy)]
pub struct Mark {
    log: usize,
    gates: usize,
    state: usize,
}

pub struct Target {
    pub public: SocketAddr,
    pub internal: SocketAddr,
    pub host: String,
    pub public_url: String,
    pub credentials: Credentials,
    /// The document the Mode S server serves.
    pub served: Option<Document>,
    stub: Stub,
}

impl Target {
    /// Mode S: the whole server over the per-account fakes; B is the member of the test authenticator.
    pub async fn stub() -> Target {
        let script = Script::default();
        let world = Arc::new(World::default());
        world.own(MEMBER_ACCOUNT, MEMBER_SESSION);
        world.own(SHARE_ACCOUNT, SHARED_REVISION);
        let services = ApiServices {
            authenticator: Arc::new(ScriptedAuthenticator::default()),
            worker_auth: Arc::new(ScriptedWorkerAuth::default()),
            sign_in: RecordingSignIn::new(&script),
            sessions: Gate::new(RecordingSessions::new(&script), &world),
            device_grants: Gate::new(RecordingDeviceGrants::new(&script), &world),
            invites: RecordingInvites::new(&script),
            admin: RecordingAdmin::new(&script),
            accounts: RecordingAccounts::new(&script),
            account_deletion: RecordingDeletion::new(&script),
            tree: Gate::new(RecordingTree::new(&script), &world),
            tree_reader: Gate::new(RecordingTreeReader::new(&script), &world),
            uploads: Gate::new(RecordingUploads::new(&script), &world),
            commits: Gate::new(RecordingCommits::new(&script), &world),
            downloads: Gate::new(RecordingDownloads::new(&script), &world),
            change_feed: RecordingFeed::new(&script),
            shares: Gate::new(RecordingShares::new(&script), &world),
            public_shares: RecordingPublicShares::new(&script),
            user_shares: Gate::new(RecordingUserShares::new(&script), &world),
            shared_tree: Gate::new(RecordingSharedTree::new(&script), &world),
            shared_uploads: Gate::new(RecordingSharedUploads::new(&script), &world),
            people: RecordingPeople::new(&script),
            derived: Gate::new(RecordingDerived::new(&script), &world),
            thumbnail_states: RecordingThumbnailStates::new(&script),
            vault: Some(Gate::new(RecordingVault::new(&script), &world)),
            trash: Gate::new(RecordingTrash::new(&script), &world),
            versions: Gate::new(RecordingVersions::new(&script), &world),
            storage_machines: StorageMachineServices {
                lending: Gate::new(LentStub::new(&script), &world),
                ..storage_machine_services(&script, Arc::default())
            },
            ..stub_services(&script, new_metrics())
        };
        let config = default_config();
        let public_url = config.public_url.clone();
        let server = HttpServer::new(services, config)
            .expect("server builds")
            .with_data_servers(data_server_services(
                &script,
                Arc::new(ScriptedDataServerAuth::default()),
            ));
        let served =
            Document::parse(server.openapi().as_bytes()).expect("the served document parses");
        let bound = server.bind().await.expect("listeners bind");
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
        Target {
            public,
            internal,
            host: "sunnycloud.test".to_owned(),
            public_url,
            credentials: Credentials {
                cookie: SESSION_COOKIE.to_owned(),
                member: MEMBER_TOKEN.to_owned(),
                admin: ADMIN_TOKEN.to_owned(),
            },
            served: Some(served),
            stub: Stub {
                script,
                world,
                stop,
                task,
            },
        }
    }

    pub async fn stop(self) {
        let stub = self.stub;
        stub.stop.send(()).expect("server is running");
        tokio::time::timeout(EVENT_BOUND, stub.task)
            .await
            .expect("serve returns after the signal")
            .expect("serve does not panic");
    }

    /// Case data for `owner`.
    pub fn has_case_data(&self, owner: &str) -> bool {
        samples::has_case_data(owner)
    }

    pub fn has_per_account_fake(&self, owner: &str) -> bool {
        PER_ACCOUNT_FAKES.contains(&owner)
    }

    /// Scripts the success of `owner`'s port calls.
    pub fn prepare(&self, owner: &str) {
        samples::prepare(&self.stub.script, owner);
    }

    /// An id owned by account A.
    pub fn id_a(&self) -> String {
        self.stub
            .world
            .mint(Some(super::world::ACCOUNT_A))
            .to_string()
    }

    /// An id of the account that shares one item with B, outside that item.
    pub fn id_of_share_owner(&self) -> String {
        self.stub.world.mint(Some(SHARE_ACCOUNT)).to_string()
    }

    /// An id owned by account B, the member of the test authenticator.
    pub fn id_b(&self) -> String {
        self.stub.world.mint(Some(MEMBER_ACCOUNT)).to_string()
    }

    /// An id no account owns.
    pub fn random_id(&self) -> String {
        self.stub.world.mint(None).to_string()
    }

    pub fn mark(&self) -> Option<Mark> {
        Some(Mark {
            log: self.stub.script.log().len(),
            gates: self.stub.world.calls().len(),
            state: self.stub.script.state_changes(),
        })
    }

    pub fn seen_since(&self, mark: Option<Mark>) -> Option<Seen> {
        let mark = mark?;
        Some(Seen {
            log: self.stub.script.log().split_off(mark.log),
            gate_calls: self.stub.world.calls().split_off(mark.gates),
            state_changes: self.stub.script.state_changes() - mark.state,
        })
    }

    /// `built` with `extra` headers, to the listener its operation is on.
    pub async fn send(&self, built: &Built, extra: &[(String, String)]) -> Reply {
        let addr = if built.internal {
            self.internal
        } else {
            self.public
        };
        let (content_type, body) = built.body();
        let stream = TcpStream::connect(addr).await.expect("tcp connect");
        let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
            .await
            .expect("h1 handshake");
        tokio::spawn(connection);
        let mut builder = Request::builder()
            .method(built.method.as_str())
            .uri(built.target.as_str())
            .header("host", self.host.as_str());
        if let Some(content_type) = content_type {
            builder = builder
                .header("content-type", content_type)
                .header("content-length", body.len());
        }
        for (name, value) in built.headers.iter().chain(extra) {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let request = builder.body(Full::new(Bytes::from(body))).expect("request");
        let response = tokio::time::timeout(EVENT_BOUND, sender.send_request(request))
            .await
            .expect("the answer comes in time")
            .expect("h1 response");
        let (head, incoming) = response.into_parts();
        let body = incoming.collect().await.expect("body").to_bytes().to_vec();
        Reply {
            status: head.status.as_u16(),
            headers: head.headers,
            body,
        }
    }
}

/// The body of an answer to compare a pair: a problem without its `request_id`, anything else as sent.
pub fn comparable(reply: &Reply) -> (u16, Value) {
    let body = match serde_json::from_slice::<Value>(&reply.body) {
        Ok(Value::Object(mut members)) => {
            members.remove("request_id");
            Value::Object(members)
        }
        Ok(other) => other,
        Err(_) => Value::String(String::from_utf8_lossy(&reply.body).into_owned()),
    };
    (reply.status, body)
}
