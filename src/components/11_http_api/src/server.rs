use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use contracts::{DriveImportNotifier, LiveEditing, ThumbNotifier};
use sc_observability::{Liveness, ReadinessRegistry, log_info, ops_router};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::accept::AcceptLoop;
use crate::config::HttpConfig;
use crate::csrf::CsrfGuard;
use crate::error::{HttpServerError, Listener};
use crate::limits::BodyLimits;
use crate::metrics::HttpMetrics;
use crate::middleware::Middleware;
use crate::realtime::RealtimeLimits;
use crate::registry::{
    OpenApiDocument, RouteContext, RouteDef, document, mount, production_routes, served_routes,
    validate, vault_routes,
};
use crate::services::{ApiServices, DataServerServices};
use crate::spa::SpaBundle;
#[cfg(feature = "test-clock")]
use crate::test_clock::{self, TestClockListener};
use crate::version::VersionGate;
use crate::write_cap::WriteCap;

/// The document of a server without the vault slot (v1.0 and v1.1 builds), as `HttpServer::openapi` returns and
/// `GET /api/v1/openapi.json` serves it there; a server whose slot is filled adds the vault operations.
pub fn current_document() -> OpenApiDocument {
    document(&production_routes())
}

/// The document of a v1.2 server, whose vault slot is filled: [`current_document`] plus the vault operations.
pub fn vault_document() -> OpenApiDocument {
    let mut routes = production_routes();
    routes.extend(vault_routes());
    document(&routes)
}

/// The API server: its listeners (public, internal, ops, and in test builds test-clock) over one accept loop.
pub struct HttpServer {
    services: Arc<ApiServices>,
    config: HttpConfig,
    accept: AcceptLoop,
    http_metrics: Arc<HttpMetrics>,
    middleware: Middleware,
    version_gate: Arc<VersionGate>,
    csrf: Arc<CsrfGuard>,
    body_limits: Arc<BodyLimits>,
    write_cap: Arc<WriteCap>,
    routes: Vec<RouteDef>,
    openapi: OpenApiDocument,
    spa: Option<Arc<SpaBundle>>,
    realtime: RealtimeLimits,
    thumb_events: Option<Arc<dyn ThumbNotifier>>,
    drive_imports: Option<Arc<dyn DriveImportNotifier>>,
    data_servers: Option<Arc<DataServerServices>>,
    live_edit: Option<Arc<dyn LiveEditing>>,
}

/// A server whose listeners are bound, with their local addresses known.
pub struct BoundServer {
    accept: AcceptLoop,
    public: TcpListener,
    public_addr: SocketAddr,
    public_app: Router,
    internal: TcpListener,
    internal_addr: SocketAddr,
    internal_app: Router,
    ops: TcpListener,
    ops_addr: SocketAddr,
    ops_app: Router,
    #[cfg(feature = "test-clock")]
    test_clock: TestClockListener,
    liveness: Liveness,
    feed_shutdown: CancellationToken,
    shutdown_grace: Duration,
}

impl HttpServer {
    pub fn new(services: ApiServices, config: HttpConfig) -> Result<Self, HttpServerError> {
        let accept = AcceptLoop::new(&config, &services.metrics)?;
        let http_metrics = Arc::new(HttpMetrics::register(&services.metrics)?);
        let routes = served_routes(&services);
        validate(&routes)?;
        let middleware = Middleware::new(
            &config,
            Arc::clone(&services.clock),
            Arc::clone(&http_metrics),
            routes.iter().map(|route| route.spec.path),
        )?;
        let version_gate = VersionGate::new(
            &config,
            Arc::clone(&http_metrics),
            Arc::clone(&services.clock),
        )?;
        let csrf = CsrfGuard::new(&config.public_url, Arc::clone(&services.clock))?;
        let body_limits = BodyLimits::new(
            &config,
            Arc::clone(&http_metrics),
            Arc::clone(&services.clock),
        );
        let write_cap = WriteCap::new(config.max_writes_per_account, Arc::clone(&services.clock));
        let openapi = document(&routes);
        Ok(HttpServer {
            services: Arc::new(services),
            config,
            accept,
            http_metrics,
            middleware,
            version_gate,
            csrf,
            body_limits,
            write_cap,
            routes,
            openapi,
            spa: None,
            realtime: RealtimeLimits::default(),
            thumb_events: None,
            drive_imports: None,
            data_servers: None,
            live_edit: None,
        })
    }

    /// Serves the bundled web app: its static files, and its index for every other non-`/api` path.
    pub fn with_spa(mut self, bundle: SpaBundle) -> Self {
        self.spa = Some(Arc::new(bundle));
        self
    }

    /// Other numbers for the realtime channel than the contract's defaults (tests shorten them).
    pub fn with_realtime_limits(mut self, limits: RealtimeLimits) -> Self {
        self.realtime = limits;
        self
    }

    /// The process-wide preview events the realtime sockets push as `ThumbState` frames (08 announces them).
    pub fn with_thumb_events(mut self, events: Arc<dyn ThumbNotifier>) -> Self {
        self.thumb_events = Some(events);
        self
    }

    /// The process-wide Google Drive import progress the realtime sockets push as `DriveImport` frames (03 announces
    /// it, AZ-4725).
    pub fn with_drive_imports(mut self, imports: Arc<dyn DriveImportNotifier>) -> Self {
        self.drive_imports = Some(imports);
        self
    }

    /// The ports of the data server routes. Without them every data server route, the join exchange and the admin
    /// data server routes refuse every caller with the same 403.
    pub fn with_data_servers(mut self, ports: DataServerServices) -> Self {
        self.data_servers = Some(Arc::new(ports));
        self
    }

    /// The rooms of files edited together (22, ADR-025). Without them no file can be opened for live editing.
    pub fn with_live_edit(mut self, rooms: Arc<dyn LiveEditing>) -> Self {
        self.live_edit = Some(rooms);
        self
    }

    /// The HTTP metric families registered by [`HttpServer::new`], for the layers that increment them.
    pub fn http_metrics(&self) -> Arc<HttpMetrics> {
        Arc::clone(&self.http_metrics)
    }

    /// Binds the public, internal and ops listeners. Split from [`HttpServer::run`] so a caller that bound
    /// port 0 can read the addresses back.
    pub async fn bind(self) -> Result<BoundServer, HttpServerError> {
        let (public, public_addr) = bind(Listener::Public, self.config.public_addr).await?;
        let (internal, internal_addr) = bind(Listener::Internal, self.config.internal_addr).await?;
        let (ops, ops_addr) = bind(Listener::Ops, self.config.ops_addr).await?;
        #[cfg(feature = "test-clock")]
        let test_clock = {
            let (listener, addr) = bind(Listener::TestClock, self.config.test_clock_addr).await?;
            let app = self.middleware.wrap(
                test_clock::router(Arc::clone(&self.services.offset_clock)).merge(
                    crate::test_hold::router(
                        Arc::clone(&self.services.worker_hold),
                        Arc::clone(&self.services.offset_clock),
                    ),
                ),
            );
            TestClockListener {
                listener,
                addr,
                app,
            }
        };
        let liveness = Liveness::new();
        let context = RouteContext {
            services: Arc::clone(&self.services),
            public_url: self.config.public_url.clone(),
            openapi: self.openapi.clone(),
            server_info: self.config.server_info.clone(),
            credentials: self.config.credentials.clone(),
            version_gate: Arc::clone(&self.version_gate),
            csrf: Arc::clone(&self.csrf),
            body_limits: Arc::clone(&self.body_limits),
            write_cap: Arc::clone(&self.write_cap),
            realtime: self.realtime,
            thumb_events: self.thumb_events.clone(),
            drive_imports: self.drive_imports.clone(),
            data_servers: self.data_servers.clone(),
            live_edit: self.live_edit.clone(),
        };
        let routers = mount(&self.routes, &context, self.spa.clone());
        Ok(BoundServer {
            accept: self.accept,
            public,
            public_addr,
            public_app: self.middleware.wrap(routers.public),
            internal,
            internal_addr,
            internal_app: self.middleware.wrap(routers.internal),
            ops,
            ops_addr,
            ops_app: ops_app(&self.services, liveness.clone()),
            #[cfg(feature = "test-clock")]
            test_clock,
            liveness,
            feed_shutdown: self.services.feed_shutdown.clone(),
            shutdown_grace: self.config.shutdown_grace,
        })
    }

    /// Binds every listener, serves until `shutdown_signal` completes, then shuts down as [`BoundServer::serve`]
    /// describes and returns.
    pub async fn run(
        self,
        shutdown_signal: impl Future<Output = ()>,
    ) -> Result<(), HttpServerError> {
        self.bind().await?.serve(shutdown_signal).await
    }

    pub fn openapi(&self) -> OpenApiDocument {
        self.openapi.clone()
    }
}

impl BoundServer {
    pub fn public_addr(&self) -> SocketAddr {
        self.public_addr
    }

    pub fn internal_addr(&self) -> SocketAddr {
        self.internal_addr
    }

    pub fn ops_addr(&self) -> SocketAddr {
        self.ops_addr
    }

    #[cfg(feature = "test-clock")]
    pub fn test_clock_addr(&self) -> SocketAddr {
        self.test_clock.addr
    }

    /// Serves until `shutdown_signal` completes, then, in this order: `/readyz` answers 503, every listener stops
    /// accepting, the held long-polls are woken (`ApiServices::feed_shutdown`), and the open connections are
    /// closed gracefully for at most `shutdown_grace`, after which a response still streaming is aborted. Returns
    /// when no connection is open, so within the grace plus the time to drop the connections. Each of the four
    /// steps logs one INFO line when done (`serve`'s shutdown log, IT-12-8).
    pub async fn serve(
        self,
        shutdown_signal: impl Future<Output = ()>,
    ) -> Result<(), HttpServerError> {
        let stop = CancellationToken::new();
        let public = self
            .accept
            .serve(self.public, self.public_app, stop.clone());
        let internal = self
            .accept
            .serve(self.internal, self.internal_app, stop.clone());
        let ops = self.accept.serve(self.ops, self.ops_app, stop.clone());
        #[cfg(feature = "test-clock")]
        let test_clock =
            self.accept
                .serve(self.test_clock.listener, self.test_clock.app, stop.clone());
        #[cfg(not(feature = "test-clock"))]
        let test_clock = std::future::ready(());
        let liveness = self.liveness;
        let signal = async {
            shutdown_signal.await;
            liveness.shut_down();
            log_info!("http shutdown: readiness 503");
            stop.cancel();
        };
        // The accept loops own their listeners, so once they are joined nothing accepts any more.
        tokio::join!(public, internal, ops, test_clock, signal);
        log_info!("http shutdown: listeners stopped accepting");
        self.feed_shutdown.cancel();
        log_info!("http shutdown: long-polls woken");
        self.accept.close_connections(self.shutdown_grace).await;
        log_info!("http shutdown: connections drained");
        Ok(())
    }
}

async fn bind(
    listener: Listener,
    addr: SocketAddr,
) -> Result<(TcpListener, SocketAddr), HttpServerError> {
    let bind_error = |source| HttpServerError::Bind {
        listener,
        addr,
        source,
    };
    let bound = TcpListener::bind(addr).await.map_err(bind_error)?;
    let local = bound.local_addr().map_err(bind_error)?;
    Ok((bound, local))
}

fn ops_app(services: &ApiServices, liveness: Liveness) -> Router {
    let mut readiness = ReadinessRegistry::new();
    for check in &services.readiness {
        readiness.add(Arc::clone(check));
    }
    ops_router(Arc::clone(&services.metrics), readiness, liveness)
}
