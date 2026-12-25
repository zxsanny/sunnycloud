//! One handler per operation on an item shared with the caller. Each reads its request, then opens the share again, so
//! an ended one answers as a random id does. 02 decides what the share reaches; the content calls of 03 and 08 run as
//! the owner and take only a file or revision that 02 has just answered, never an id of the request.

use axum::Json;
use axum::body::Body;
use axum::extract::{RawPathParams, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::IntoResponse;
use contracts::{
    DerivedKind, LiveFile, LiveFileLookup, RevisionOrCurrent, SharedScope, TreeReaderError,
};
use uuid::Uuid;

use crate::content::{content_response, download_options};
use crate::json_body::{self, malformed};
use crate::problem::ApiProblem;
use crate::registry::media::wire::thumbnail_kind;
use crate::registry::request::{
    Answer, BODY_LIMIT, Services, User, only_folders, query_number, query_text, query_uuid,
    query_value, refused, uuid_param,
};
use crate::registry::tree::{corrupt, wire};

const SIZE_PARAM: &str = "size";

pub(super) async fn get_node(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    let scope = open(&services, &user, &params).await?;
    let node = services
        .shared_tree
        .get_node(&scope, id)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::node_view(&node)).into_response())
}

pub(super) async fn create_folder(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let request = wire::create_folder(&body).ok_or_else(|| malformed(user.request_id))?;
    let scope = open(&services, &user, &params).await?;
    let node = services
        .shared_tree
        .create_folder(&scope, request.parent_id, &request.name)
        .await
        .map_err(refused(user.request_id))?;
    Ok((StatusCode::CREATED, Json(wire::node_view(&node))).into_response())
}

pub(super) async fn update_node(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    body: Body,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let request = wire::update_node(&body).ok_or_else(|| malformed(user.request_id))?;
    let scope = open(&services, &user, &params).await?;
    let node = services
        .shared_tree
        .update_node(&scope, id, request.name.as_deref(), request.parent_id)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(wire::node_view(&node)).into_response())
}

pub(super) async fn delete_node(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    uri: Uri,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    let base_revision = query_uuid(&uri, "base_revision", user.request_id)?;
    let scope = open(&services, &user, &params).await?;
    services
        .shared_tree
        .delete_node(&scope, id, base_revision)
        .await
        .map_err(refused(user.request_id))?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub(super) async fn list_children(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    uri: Uri,
) -> Answer {
    let folder = uuid_param(&params, "id", user.request_id)?;
    let after = query_text(&uri, "after", user.request_id)?;
    let limit = query_number(&uri, "limit", user.request_id)?.unwrap_or(wire::DEFAULT_PAGE_LIMIT);
    let scope = open(&services, &user, &params).await?;
    let page = if only_folders(&uri, user.request_id)? {
        let folders = services
            .shared_tree
            .list_folders(&scope, folder, after.as_deref(), limit);
        folders.await
    } else {
        let children = services
            .shared_tree
            .list_children(&scope, folder, after.as_deref(), limit);
        children.await
    }
    .map_err(refused(user.request_id))?;
    Ok(Json(wire::listing(&page)).into_response())
}

pub(super) async fn get_revision(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
) -> Answer {
    let id = uuid_param(&params, "id", user.request_id)?;
    let scope = open(&services, &user, &params).await?;
    let revision = services
        .shared_tree
        .get_revision(&scope, id)
        .await
        .map_err(refused(user.request_id))?;
    let view = wire::revision_view(&revision).map_err(corrupt(user.request_id))?;
    Ok(Json(view).into_response())
}

pub(super) async fn node_content(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    method: Method,
    headers: HeaderMap,
) -> Answer {
    let (scope, file) = shared_file(&services, &user, &params).await?;
    let revision = file
        .revision
        .ok_or_else(|| ApiProblem::from_port(TreeReaderError::NotFound, user.request_id))?;
    serve_revision(&services, &user, &scope, revision.id, &method, &headers).await
}

pub(super) async fn revision_content(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    method: Method,
    headers: HeaderMap,
) -> Answer {
    let id = uuid_param(&params, "revision_id", user.request_id)?;
    let scope = open(&services, &user, &params).await?;
    let revision = services
        .shared_tree
        .get_revision(&scope, id)
        .await
        .map_err(refused(user.request_id))?;
    serve_revision(&services, &user, &scope, revision.id, &method, &headers).await
}

pub(super) async fn thumbnail(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
) -> Answer {
    let kind = thumbnail_kind(query_value(&uri, SIZE_PARAM))
        .ok_or_else(|| ApiProblem::validation(SIZE_PARAM, "invalid", user.request_id))?;
    derived(&services, &user, &params, kind, &method, &headers).await
}

pub(super) async fn transcode(
    State(services): State<Services>,
    user: User,
    params: RawPathParams,
    method: Method,
    headers: HeaderMap,
) -> Answer {
    let kind = DerivedKind::Transcode;
    derived(&services, &user, &params, kind, &method, &headers).await
}

/// The share the path names, when it is open for the caller. Read from the database on every request.
pub(in crate::registry) async fn open(
    services: &Services,
    user: &User,
    params: &RawPathParams,
) -> Result<SharedScope, ApiProblem> {
    let share = uuid_param(params, "share_id", user.request_id)?;
    services
        .user_shares
        .open(user.account, share)
        .await
        .map_err(refused(user.request_id))
}

/// The share with the live file of it that the path names.
async fn shared_file(
    services: &Services,
    user: &User,
    params: &RawPathParams,
) -> Result<(SharedScope, LiveFile), ApiProblem> {
    let node = uuid_param(params, "node_id", user.request_id)?;
    let scope = open(services, user, params).await?;
    match services.shared_tree.resolve_live_file(&scope, node).await {
        Ok(LiveFileLookup::Found(file)) => Ok((scope, file)),
        Ok(LiveFileLookup::Gone) => Err(ApiProblem::from_port(
            TreeReaderError::NotFound,
            user.request_id,
        )),
        Err(error) => Err(ApiProblem::from_port(error, user.request_id)),
    }
}

/// `retained_ok` stays false: a revision that was replaced after 02 answered is not served.
async fn serve_revision(
    services: &Services,
    user: &User,
    scope: &SharedScope,
    revision: Uuid,
    method: &Method,
    headers: &HeaderMap,
) -> Answer {
    let target = RevisionOrCurrent::Revision(revision);
    let opened = services
        .downloads
        .open_revision_content(scope.owner(), target, download_options(headers))
        .await;
    Ok(content_response(opened, method, user.request_id))
}

async fn derived(
    services: &Services,
    user: &User,
    params: &RawPathParams,
    kind: DerivedKind,
    method: &Method,
    headers: &HeaderMap,
) -> Answer {
    let (scope, file) = shared_file(services, user, params).await?;
    let derived = services
        .derived
        .open_derived_for(scope.owner(), &file, kind)
        .await
        .map_err(refused(user.request_id))?;
    let opened = services
        .downloads
        .open_blob_content(
            scope.owner(),
            derived.blob,
            Some(derived.media_type),
            download_options(headers),
        )
        .await;
    Ok(content_response(opened, method, user.request_id))
}
