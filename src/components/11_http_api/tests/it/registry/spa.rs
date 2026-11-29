use sunnycloud_http_api::{HttpServer, SpaBundle};

use crate::harness::router_server::request;
use crate::harness::{Script, default_config, new_metrics, stub_services};

const INDEX: &str = "<!doctype html><title>sunnycloud</title>";
const SCRIPT: &str = "console.log('app');";

struct Running {
    public: std::net::SocketAddr,
    internal: std::net::SocketAddr,
    stop: tokio::sync::oneshot::Sender<()>,
    task: tokio::task::JoinHandle<Result<(), sunnycloud_http_api::HttpServerError>>,
}

async fn start(bundle: Option<SpaBundle>) -> Running {
    let mut server = HttpServer::new(
        stub_services(&Script::default(), new_metrics()),
        default_config(),
    )
    .expect("server builds");
    if let Some(bundle) = bundle {
        server = server.with_spa(bundle);
    }
    let bound = server.bind().await.expect("listeners bind");
    let (public, internal) = (bound.public_addr(), bound.internal_addr());
    let (stop, signal) = tokio::sync::oneshot::channel::<()>();
    let task = tokio::spawn(bound.serve(async move {
        signal.await.ok();
    }));
    Running {
        public,
        internal,
        stop,
        task,
    }
}

impl Running {
    async fn finish(self) {
        self.stop.send(()).expect("server is running");
        self.task
            .await
            .expect("serve joins")
            .expect("serve returns");
    }
}

fn bundle() -> SpaBundle {
    SpaBundle::new(INDEX)
        .with_asset("/assets/app.js", "text/javascript", SCRIPT)
        .with_asset("/favicon.svg", "image/svg+xml", "<svg/>")
}

/// The status and `Cache-Control` of one GET over a fresh HTTP/1.1 connection.
async fn cache_control(addr: std::net::SocketAddr, path: &str) -> (u16, Option<String>) {
    let stream = tokio::net::TcpStream::connect(addr)
        .await
        .expect("tcp connect");
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(stream))
            .await
            .expect("h1 handshake");
    tokio::spawn(connection);
    let request = hyper::Request::builder()
        .method("GET")
        .uri(path)
        .header("host", "sunnycloud.test")
        .body(http_body_util::Empty::<hyper::body::Bytes>::new())
        .expect("request");
    let response = sender.send_request(request).await.expect("h1 response");
    let value = response
        .headers()
        .get("cache-control")
        .map(|value| value.to_str().expect("header text").to_owned());
    (response.status().as_u16(), value)
}

#[tokio::test]
async fn a_non_api_path_gets_the_bundle_index() {
    // Arrange
    let server = start(Some(bundle())).await;

    // Act
    let deep = request(server.public, "GET", "/files/a/b").await;
    let root = request(server.public, "GET", "/").await;

    // Assert
    for answer in [&deep, &root] {
        assert_eq!(answer.status, 200);
        assert_eq!(
            answer.content_type.as_deref(),
            Some("text/html; charset=utf-8")
        );
        assert_eq!(answer.body, INDEX.as_bytes());
    }
    server.finish().await;
}

#[tokio::test]
async fn a_bundled_file_is_served_as_itself_and_head_has_no_body() {
    // Arrange
    let server = start(Some(bundle())).await;

    // Act
    let script = request(server.public, "GET", "/assets/app.js").await;
    let head = request(server.public, "HEAD", "/files/a/b").await;

    // Assert
    assert_eq!(script.status, 200);
    assert_eq!(script.content_type.as_deref(), Some("text/javascript"));
    assert_eq!(script.body, SCRIPT.as_bytes());
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());
    assert_eq!(head.content_length, Some(INDEX.len().to_string()));
    server.finish().await;
}

#[tokio::test]
async fn an_unknown_api_path_is_a_404_problem_never_the_index() {
    // Arrange
    let server = start(Some(bundle())).await;

    // Act
    let answers = [
        request(server.public, "GET", "/api/v1/nope").await,
        request(server.public, "GET", "/api/v1/vaults/1").await,
        request(server.public, "GET", "/api/v2/server-info").await,
        request(server.public, "GET", "/api").await,
        request(server.public, "POST", "/files/a/b").await,
    ];

    // Assert
    for answer in &answers {
        assert_eq!(answer.status, 404);
        assert_eq!(
            answer.content_type.as_deref(),
            Some("application/problem+json")
        );
        let body = answer.json();
        assert_eq!(body["code"], "not_found");
        assert_eq!(body["status"], 404);
        assert_ne!(answer.body, INDEX.as_bytes());
    }
    server.finish().await;
}

#[tokio::test]
async fn the_ops_paths_and_the_test_and_internal_trees_are_a_404_problem_never_the_index() {
    // Arrange
    let server = start(Some(bundle())).await;
    let paths = [
        "/healthz",
        "/readyz",
        "/metrics",
        "/test",
        "/test/clock",
        "/internal",
        "/internal/v1/test/clock-offset",
    ];

    // Act
    let mut answers = Vec::new();
    for path in paths {
        answers.push((path, request(server.public, "GET", path).await));
    }
    let head = request(server.public, "HEAD", "/metrics").await;

    // Assert
    for (path, answer) in &answers {
        assert_eq!(answer.status, 404, "{path}");
        assert_eq!(
            answer.content_type.as_deref(),
            Some("application/problem+json"),
            "{path}"
        );
        assert_eq!(answer.json()["code"], "not_found", "{path}");
        assert_ne!(answer.body, INDEX.as_bytes(), "{path}");
    }
    assert_eq!(head.status, 404);
    assert_eq!(
        head.content_type.as_deref(),
        Some("application/problem+json")
    );
    server.finish().await;
}

#[tokio::test]
async fn client_routes_and_unknown_pages_still_get_the_index_next_to_the_reserved_paths() {
    // Arrange
    let server = start(Some(bundle())).await;
    // Look-alikes of the reserved paths are web app paths: the match is on whole segments of the raw path.
    let paths = [
        "/files/x",
        "/vault",
        "/s/abc",
        "/no-such-page",
        "/metrics/x",
        "/testing",
        "/internals",
        "/Healthz",
    ];

    // Act
    let mut answers = Vec::new();
    for path in paths {
        answers.push((path, request(server.public, "GET", path).await));
    }

    // Assert
    for (path, answer) in &answers {
        assert_eq!(answer.status, 200, "{path}");
        assert_eq!(answer.body, INDEX.as_bytes(), "{path}");
    }
    server.finish().await;
}

#[tokio::test]
async fn hashed_assets_are_cached_for_a_year_and_the_index_and_unhashed_files_revalidate() {
    // Arrange
    let server = start(Some(bundle())).await;

    // Act
    let asset = cache_control(server.public, "/assets/app.js").await;
    let others = [
        ("/", cache_control(server.public, "/").await),
        (
            "/files/a/b",
            cache_control(server.public, "/files/a/b").await,
        ),
        (
            "/favicon.svg",
            cache_control(server.public, "/favicon.svg").await,
        ),
        (
            "/assets/missing.js",
            cache_control(server.public, "/assets/missing.js").await,
        ),
    ];

    // Assert
    assert_eq!(
        asset,
        (200, Some("public, max-age=31536000, immutable".to_owned()))
    );
    for (path, answer) in others {
        assert_eq!(answer, (200, Some("no-cache".to_owned())), "{path}");
    }
    server.finish().await;
}

#[tokio::test]
async fn api_answers_keep_no_store_next_to_the_bundle() {
    // Arrange
    let server = start(Some(bundle())).await;

    // Act
    let known = cache_control(server.public, "/api/v1/server-info").await;
    let unknown = cache_control(server.public, "/api/v1/nope").await;
    let reserved = cache_control(server.public, "/metrics").await;

    // Assert
    assert_eq!(known, (200, Some("no-store".to_owned())));
    assert_eq!(unknown, (404, Some("no-store".to_owned())));
    assert_eq!(reserved, (404, Some("no-store".to_owned())));
    server.finish().await;
}

#[tokio::test]
async fn without_a_bundle_every_unknown_path_is_a_404_problem() {
    // Arrange
    let server = start(None).await;

    // Act
    let answer = request(server.public, "GET", "/files/a/b").await;

    // Assert
    assert_eq!(answer.status, 404);
    assert_eq!(answer.json()["code"], "not_found");
    server.finish().await;
}

#[tokio::test]
async fn the_bundle_is_not_served_on_the_internal_listener() {
    // Arrange
    let server = start(Some(bundle())).await;

    // Act
    let answer = request(server.internal, "GET", "/files/a/b").await;

    // Assert
    assert_eq!(answer.status, 404);
    assert_eq!(answer.json()["code"], "not_found");
    server.finish().await;
}

#[tokio::test]
async fn the_known_api_routes_still_win_over_the_fallback() {
    // Arrange
    let server = start(Some(bundle())).await;

    // Act
    let info = request(server.public, "GET", "/api/v1/server-info").await;

    // Assert
    assert_eq!(info.status, 200);
    assert_eq!(info.json()["block_size"], 2_097_152);
    server.finish().await;
}
