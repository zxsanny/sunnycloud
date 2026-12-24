//! Bind, call the one `FileVersions` method, map the result. A path with a share runs as a member of it, any other as
//! the owner.

use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::{RawPathParams, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use contracts::{LiveEditing, RevisionOrCurrent, VersionCaller, VersionPage};
use sc_error::ErrorCode;
use uuid::Uuid;

use super::wire::{self, DEFAULT_LIMIT, MAX_LIMIT};
use crate::content::{content_response, download_options};
use crate::problem::ApiProblem;
use crate::registry::request::{
    Answer, Services, User, query_number, query_text, refused, uuid_param,
};
use crate::registry::shared_files;

pub(super) async fn list(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    uri: Uri,
) -> Answer {
    let node = uuid_param(&params, "node_id", user.request_id)?;
    let after = query_text(&uri, "after", user.request_id)?;
    let limit = query_number(&uri, "limit", user.request_id)?
        .unwrap_or(DEFAULT_LIMIT)
        .clamp(1, MAX_LIMIT);
    let caller = caller(&services, &user, &params).await?;
    let page = services
        .versions
        .list_versions(&caller, node, after.as_deref(), limit)
        .await
        .map_err(refused(user.request_id))?;
    let names = author_names(&services, &user, &page).await?;
    Ok(Json(wire::page(&page, &names)).into_response())
}

/// 02 answers first whether the caller may have this version; only then may 03 open one that was replaced.
pub(super) async fn content(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    method: Method,
    headers: HeaderMap,
) -> Answer {
    let node = uuid_param(&params, "node_id", user.request_id)?;
    let revision = uuid_param(&params, "revision_id", user.request_id)?;
    let caller = caller(&services, &user, &params).await?;
    let version = services
        .versions
        .get_version(&caller, node, revision)
        .await
        .map_err(refused(user.request_id))?;
    let mut options = download_options(&headers);
    options.retained_ok = true;
    let target = RevisionOrCurrent::Revision(version.revision_id);
    let opened = services
        .downloads
        .open_revision_content(caller.account(), target, options)
        .await;
    Ok(content_response(opened, &method, user.request_id))
}

/// Refused while somebody edits the file: their next save would come from the replaced content. Whoever opens it right
/// after this check keeps both versions, as with any other change from outside. Asked only after 02 has answered that
/// the caller may have the version, so the refusal tells a stranger nothing.
pub(super) async fn restore(
    State(services): State<Services>,
    rooms: Option<Arc<dyn LiveEditing>>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let node = uuid_param(&params, "node_id", user.request_id)?;
    let revision = uuid_param(&params, "revision_id", user.request_id)?;
    let caller = caller(&services, &user, &params).await?;
    let versions = &services.versions;
    versions
        .get_version(&caller, node, revision)
        .await
        .map_err(refused(user.request_id))?;
    if rooms.is_some_and(|rooms| rooms.in_use(node)) {
        return Err(ApiProblem::code(ErrorCode::FileInUse, user.request_id));
    }
    versions
        .restore_version(&caller, node, revision)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn caller(
    services: &Services,
    user: &User,
    params: &RawPathParams,
) -> Result<VersionCaller, ApiProblem> {
    if params.iter().any(|(name, _)| name == "share_id") {
        let scope = shared_files::open(services, user, params).await?;
        return Ok(VersionCaller::Member(scope));
    }
    Ok(VersionCaller::Owner(user.account))
}

/// The names of the members who saved a version on this page.
async fn author_names(
    services: &Services,
    user: &User,
    page: &VersionPage,
) -> Result<HashMap<Uuid, String>, ApiProblem> {
    let mut ids: Vec<Uuid> = std::iter::once(&page.current)
        .chain(&page.earlier)
        .filter_map(|version| version.author)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let people = services
        .people
        .describe(user.account, &ids)
        .await
        .map_err(refused(user.request_id))?;
    Ok(people
        .into_iter()
        .map(|person| (person.id, person.name))
        .collect())
}
