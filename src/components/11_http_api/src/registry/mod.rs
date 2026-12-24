//! The route registry: the one list of operations from which the routers, the OpenAPI document and the
//! security matrices are generated (`api_v1_surface.md`). A route reaches a router only as a [`RouteDef`].

mod account;
mod admin;
mod classes;
mod data_server;
mod devices;
mod document;
mod feed;
mod imports;
mod media;
mod mount;
mod naming;
mod request;
mod sessions;
mod shared_files;
mod shared_uploads;
mod sharing;
mod signin;
mod spec;
mod storage_machine;
mod system;
mod transfer;
mod trash;
mod tree;
mod user_shares;
mod validate;
mod vault;
mod versions;
mod worker;

use std::sync::Arc;

pub use classes::{AuthClass, BodyClass, HttpMethod, ListenerKind, Timing};
pub use document::{OpenApiDocument, document};
pub use mount::{Routers, mount};
pub use naming::{NamingViolation, lint_path};
pub use spec::{Mount, Param, ParamLocation, ParamType, RouteDef, RouteSpec, SchemaRef};
pub use validate::{RegistryError, validate};

use crate::auth::CredentialFormat;
use crate::csrf::CsrfGuard;
use crate::limits::BodyLimits;
use crate::server_info::ServerInfo;
use crate::services::{ApiServices, DataServerServices};
use crate::version::VersionGate;

/// What a handler is built from.
pub struct RouteContext {
    pub services: Arc<ApiServices>,
    /// The configured `public_url`: the web app's origin, from which the device grant names its approval page.
    pub public_url: String,
    pub openapi: OpenApiDocument,
    pub server_info: ServerInfo,
    pub credentials: CredentialFormat,
    pub version_gate: Arc<VersionGate>,
    pub csrf: Arc<CsrfGuard>,
    pub body_limits: Arc<BodyLimits>,
    /// The writes under way per person; applied to the routes `write_cap::counts` selects.
    pub write_cap: Arc<crate::write_cap::WriteCap>,
    pub realtime: crate::realtime::RealtimeLimits,
    /// The preview events the realtime sockets push as `ThumbState`; `None` pushes none.
    pub thumb_events: Option<Arc<dyn contracts::ThumbNotifier>>,
    /// The Google Drive import's progress the realtime sockets push as `DriveImport`; `None` pushes none.
    pub drive_imports: Option<Arc<dyn contracts::DriveImportNotifier>>,
    /// The data server ports; `None` makes every data server route refuse every caller alike.
    pub data_servers: Option<Arc<DataServerServices>>,
    /// The rooms of files edited together; `None` answers every file as one that is not there.
    pub live_edit: Option<Arc<dyn contracts::LiveEditing>>,
}

/// Every operation of a server without the vault slot (v1.0 and v1.1 builds). Each group of E-21 adds its own
/// list here.
pub fn production_routes() -> Vec<RouteDef> {
    let mut routes = system::routes();
    routes.extend(signin::routes());
    routes.extend(sessions::routes());
    routes.extend(devices::routes());
    routes.extend(account::routes());
    routes.extend(admin::routes());
    routes.extend(sharing::routes());
    routes.extend(user_shares::routes());
    routes.extend(shared_files::routes());
    routes.extend(shared_uploads::routes());
    routes.extend(media::routes());
    routes.extend(tree::routes());
    routes.extend(trash::routes());
    routes.extend(versions::routes());
    routes.extend(transfer::routes());
    routes.extend(imports::routes());
    routes.extend(feed::routes());
    routes.extend(crate::realtime::routes());
    routes.extend(crate::live_edit::routes());
    routes.extend(worker::routes());
    routes.extend(data_server::routes());
    routes.extend(storage_machine::routes());
    #[cfg(feature = "test-clock")]
    routes.extend(crate::test_clock::routes());
    routes
}

/// The v1.2 vault operations (E-30/c06), served only beside a filled vault slot.
pub fn vault_routes() -> Vec<RouteDef> {
    vault::routes()
}

/// The operations a server over `services` offers, and so the ones its document lists: [`production_routes`],
/// plus [`vault_routes`] when 12 filled the vault slot. An empty slot (v1.0, v1.1) leaves no vault route in the
/// routers or the document.
pub fn served_routes(services: &ApiServices) -> Vec<RouteDef> {
    let mut routes = production_routes();
    if services.vault.is_some() {
        routes.extend(vault_routes());
    }
    routes
}
