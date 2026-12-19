//! Writes under way per person (AZ-4704): Mode S over real TCP, a cap of 2, a write route whose handler waits until
//! the test releases it, and two signed-in people (the scripted member and admin sessions).

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::routing::{MethodFilter, MethodRouter, on};
use sunnycloud_http_api::registry::{
    AuthClass, BodyClass, HttpMethod, RouteContext, RouteDef, RouteSpec, Routers, document, mount,
};
use sunnycloud_http_api::{ApiServices, HttpConfig};
use tokio::sync::Semaphore;

use crate::auth::support::{ADMIN_TOKEN, MEMBER_TOKEN, ScriptedAuthenticator, call, route};
use crate::harness::router_server::{RouterServer, route_context_for};
use crate::harness::{Script, default_config, new_metrics, stub_services, wait_until};

const HELD: &str = "/api/v1/probe/held-write";
const READ: &str = "/api/v1/probe/read";

/// Only the one test below uses the held route, so the gate and the count are not shared between tests.
static GATE: Semaphore = Semaphore::const_new(0);
static ENTERED: AtomicUsize = AtomicUsize::new(0);

async fn held() -> &'static str {
    ENTERED.fetch_add(1, Ordering::SeqCst);
    GATE.acquire()
        .await
        .expect("the gate is never closed")
        .forget();
    "done"
}

fn held_write(_context: &RouteContext, filter: MethodFilter) -> MethodRouter {
    on(filter, held)
}

async fn entered(count: usize) {
    wait_until(&format!("{count} writes in their handler"), || async move {
        ENTERED.load(Ordering::SeqCst) == count
    })
    .await;
}

fn start_write(server: &RouterServer, token: &'static str) -> tokio::task::JoinHandle<u16> {
    let addr = server.addr;
    tokio::spawn(async move { call(addr, "POST", HELD, Some(token)).await.status })
}

async fn start() -> RouterServer {
    let defs = vec![
        RouteDef::new(
            RouteSpec::new(
                HttpMethod::Post,
                HELD,
                "Test::held",
                AuthClass::Session,
                BodyClass::None,
            )
            .summary("A write held until released"),
            held_write,
        ),
        route(HttpMethod::Get, READ, AuthClass::Session),
    ];
    let config = HttpConfig {
        max_writes_per_account: 2,
        ..default_config()
    };
    let script = Script::default();
    let services = ApiServices {
        authenticator: Arc::new(ScriptedAuthenticator::default()),
        ..stub_services(&script, new_metrics())
    };
    let context = RouteContext {
        services: Arc::new(services),
        ..route_context_for(config, document(&defs), &script)
    };
    let Routers { public, .. } = mount(&defs, &context, None);
    RouterServer::start(public).await
}

#[tokio::test]
async fn a_person_at_the_cap_is_refused_untouched_others_pass_and_a_freed_slot_admits_the_retry() {
    // Arrange: the member holds two writes, the cap.
    let server = start().await;
    let first = start_write(&server, MEMBER_TOKEN);
    let second = start_write(&server, MEMBER_TOKEN);
    entered(2).await;

    // Act
    let refused = call(server.addr, "POST", HELD, Some(MEMBER_TOKEN)).await;
    let read = call(server.addr, "GET", READ, Some(MEMBER_TOKEN)).await;
    let other = start_write(&server, ADMIN_TOKEN);
    entered(3).await;
    GATE.add_permits(1);
    let first_status = first.await.expect("first write task");
    let retry = start_write(&server, MEMBER_TOKEN);
    entered(4).await;
    GATE.add_permits(3);
    let statuses = [
        second.await.expect("second write task"),
        other.await.expect("other person's task"),
        retry.await.expect("retried write task"),
    ];

    // Assert
    assert_eq!(refused.status, 503);
    assert_eq!(refused.json()["code"], "overloaded");
    assert_eq!(refused.retry_after.as_deref(), Some("1"));
    assert_eq!(read.status, 200, "a read is not counted");
    assert_eq!(first_status, 200);
    assert_eq!(statuses, [200, 200, 200]);
    assert_eq!(
        ENTERED.load(Ordering::SeqCst),
        4,
        "the refused write never reached its handler"
    );
    server.stop().await;
}
