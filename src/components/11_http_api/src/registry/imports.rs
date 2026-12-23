//! The Google Drive import's runs (AZ-4723): start a run with the person's choices, pause, resume or cancel the
//! current run, turn its "Keep in sync" on or off (AZ-4724), and read it (first load only; the live state is AZ-4725's);
//! list one Drive folder's subfolders for the folder picker (AZ-4731). 03's `DriveImportService` decides
//! everything; these handlers bind, call and map. The connection's own routes are in `signin::google_drive`.

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::{StatusCode, Uri};
use axum::response::IntoResponse;
use axum::routing::on;
use contracts::{
    DRIVE_PROGRESS_SKIPPED_MAX, DriveFolderEntry, DriveImportChoices, DriveImportError, DriveRun,
    DriveRunAction, DriveRunFailure, DriveRunState,
};
use sc_clock::rfc3339;
use sc_error::ErrorCode;
use serde_json::{Value, json};

use super::SchemaRef;
use super::classes::{AuthClass, BodyClass, HttpMethod};
use super::request::{Answer, BODY_LIMIT, Services, User, query_text, refused, services};
use super::spec::{Param, ParamType, RouteDef, RouteSpec};
use crate::json_body::{self, malformed, optional, required, text};
use crate::problem::ApiProblem;

const RUNS: &str = "/api/v1/imports/google-drive/runs";
const CURRENT: &str = "/api/v1/imports/google-drive/runs/current";
const FOLDERS: &str = "/api/v1/imports/google-drive/folders";
const PARENT: &str = "parent";

/// At most this many chosen folders, each a Drive id of at most `MAX_FOLDER_ID` bytes (the table's own bounds).
const MAX_FOLDERS: usize = 1000;
const MAX_FOLDER_ID: usize = 256;
/// The target path's bound, as stored.
const MAX_TARGET: usize = 4096;

const START_ERRORS: &[ErrorCode] = &[
    ErrorCode::FeatureOff,
    ErrorCode::NotFound,
    ErrorCode::ReconnectNeeded,
    ErrorCode::ImportStateConflict,
    ErrorCode::InvalidName,
    ErrorCode::ServiceUnavailable,
];
const ACT_ERRORS: &[ErrorCode] = &[ErrorCode::NotFound, ErrorCode::ImportStateConflict];
const CURRENT_ERRORS: &[ErrorCode] = &[ErrorCode::NotFound];
const FOLDERS_ERRORS: &[ErrorCode] = &[
    ErrorCode::InvalidRequest,
    ErrorCode::FeatureOff,
    ErrorCode::NotFound,
    ErrorCode::ReconnectNeeded,
    ErrorCode::ServiceUnavailable,
];
const FOLDERS_PARAMS: &[Param] = &[Param::query(PARENT, ParamType::String)];

const START_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Post,
    RUNS,
    "DriveImportService::start",
    AuthClass::SessionOnly,
    BodyClass::Small,
)
.summary(
    "Start copying the signed-in person's Google Drive into a folder; the server plans, checks the space and copies \
     in the background",
)
.errors(START_ERRORS)
.request(START_REQUEST)
.response(DRIVE_RUN)
.success(201);

const ACT_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Patch,
    CURRENT,
    "DriveImportService::act",
    AuthClass::SessionOnly,
    BodyClass::Small,
)
.summary(
    "Pause, resume or cancel the current run, or turn its Keep in sync on or off; a pause or cancel takes effect \
     after the file under way",
)
.errors(ACT_ERRORS)
.request(ACT_REQUEST)
.response(DRIVE_RUN);

const CURRENT_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    CURRENT,
    "DriveImportService::current",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary("The active run, else the latest one; 404 when the person never started one")
.errors(CURRENT_ERRORS)
.response(DRIVE_RUN);

const FOLDERS_SPEC: RouteSpec = RouteSpec::new(
    HttpMethod::Get,
    FOLDERS,
    "DriveImportService::folders",
    AuthClass::SessionOnly,
    BodyClass::None,
)
.summary(
    "The folders directly inside one of the person's Drive folders (no `parent`: the top of My Drive), sorted by \
     name, for the folder picker; read from Google at each call",
)
.params(FOLDERS_PARAMS)
.errors(FOLDERS_ERRORS)
.response(DRIVE_FOLDERS);

pub(super) fn routes() -> Vec<RouteDef> {
    vec![
        RouteDef::new(START_SPEC, |context, filter| {
            on(filter, start).with_state(services(context))
        }),
        RouteDef::new(ACT_SPEC, |context, filter| {
            on(filter, act).with_state(services(context))
        }),
        RouteDef::new(CURRENT_SPEC, |context, filter| {
            on(filter, current).with_state(services(context))
        }),
        RouteDef::new(FOLDERS_SPEC, |context, filter| {
            on(filter, folders).with_state(services(context))
        }),
    ]
}

async fn start(State(services): State<Services>, user: User, body: Body) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let choices = choices(&body).ok_or_else(|| malformed(user.request_id))?;
    let run = services
        .google_drive_import
        .start(&user.principal, choices)
        .await
        .map_err(|error| match error {
            // A malformed chosen id is a malformed body here; `parent` is the picker's query field.
            DriveImportError::FolderInvalid => malformed(user.request_id),
            other => refused(user.request_id)(other),
        })?;
    Ok((StatusCode::CREATED, Json(run_body(&run))).into_response())
}

async fn act(State(services): State<Services>, user: User, body: Body) -> Answer {
    let body = json_body::read(body, BODY_LIMIT, user.request_id).await?;
    let action = action(&body).ok_or_else(|| malformed(user.request_id))?;
    let run = services
        .google_drive_import
        .act(&user.principal, action)
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(run_body(&run)).into_response())
}

async fn current(State(services): State<Services>, user: User) -> Answer {
    let run = services
        .google_drive_import
        .current(&user.principal)
        .await
        .map_err(refused(user.request_id))?
        .ok_or_else(|| ApiProblem::code(ErrorCode::NotFound, user.request_id))?;
    Ok(Json(run_body(&run)).into_response())
}

async fn folders(State(services): State<Services>, user: User, uri: Uri) -> Answer {
    let parent = query_text(&uri, PARENT, user.request_id)?;
    let folders = services
        .google_drive_import
        .folders(&user.principal, parent.as_deref())
        .await
        .map_err(refused(user.request_id))?;
    Ok(Json(folders_body(&folders)).into_response())
}

fn folders_body(folders: &[DriveFolderEntry]) -> Value {
    let folders: Vec<Value> = folders
        .iter()
        .map(|folder| json!({"id": folder.id, "name": folder.name}))
        .collect();
    json!({ "folders": folders })
}

/// `{target, folders?, include_shared?, keep_in_sync?}`: no folders is the whole Drive; shared files are left out
/// unless asked; "Keep in sync" is on unless turned off.
fn choices(body: &Value) -> Option<DriveImportChoices> {
    let members = json_body::object(
        body,
        &["target", "folders", "include_shared", "keep_in_sync"],
    )?;
    let target = required(members, "target", text).filter(|target| target.len() <= MAX_TARGET)?;
    let folders = optional(members, "folders", folder_ids)?.unwrap_or_default();
    let include_shared = optional(members, "include_shared", Value::as_bool)?.unwrap_or(false);
    let keep_in_sync = optional(members, "keep_in_sync", Value::as_bool)?.unwrap_or(true);
    Some(DriveImportChoices {
        folders,
        include_shared,
        target,
        keep_in_sync,
    })
}

fn folder_ids(value: &Value) -> Option<Vec<String>> {
    let items = value.as_array()?;
    if items.len() > MAX_FOLDERS {
        return None;
    }
    items
        .iter()
        .map(|item| {
            item.as_str()
                .filter(|id| !id.is_empty() && id.len() <= MAX_FOLDER_ID)
                .map(str::to_owned)
        })
        .collect()
}

fn action(body: &Value) -> Option<DriveRunAction> {
    let [action] = json_body::fields(body, ["action"])?;
    match action.as_str()? {
        "pause" => Some(DriveRunAction::Pause),
        "resume" => Some(DriveRunAction::Resume),
        "cancel" => Some(DriveRunAction::Cancel),
        "sync_on" => Some(DriveRunAction::SyncOn),
        "sync_off" => Some(DriveRunAction::SyncOff),
        _ => None,
    }
}

fn run_body(run: &DriveRun) -> Value {
    json!({
        "id": run.id,
        "state": state_text(run.state),
        "failure": run.failure.as_ref().map(failure_text),
        "choices": {
            "target": run.choices.target,
            "folders": run.choices.folders,
            "include_shared": run.choices.include_shared,
            "keep_in_sync": run.choices.keep_in_sync,
        },
        "files_total": run.files_total,
        "bytes_total": run.bytes_total,
        "free_bytes": run.free_bytes,
        "files_done": run.files_done,
        "bytes_done": run.bytes_done,
        "already_there": run.already_there,
        "skipped": run.skipped,
        "first_skipped": run
            .first_skipped
            .iter()
            .map(|file| json!({"path": file.path, "reason": file.reason}))
            .collect::<Vec<_>>(),
        "started_at": rfc3339(run.started_at),
        "finished_at": run.finished_at.map(rfc3339),
    })
}

fn state_text(state: DriveRunState) -> &'static str {
    match state {
        DriveRunState::Planning => "planning",
        DriveRunState::Running => "running",
        DriveRunState::Paused => "paused",
        DriveRunState::Syncing => "syncing",
        DriveRunState::Done => "done",
        DriveRunState::Cancelled => "cancelled",
        DriveRunState::Failed => "failed",
    }
}

/// `no_space` keeps its numbers in `bytes_total` (needed) and `free_bytes`.
fn failure_text(failure: &DriveRunFailure) -> &'static str {
    match failure {
        DriveRunFailure::NoSpace { .. } => "no_space",
        DriveRunFailure::QuotaExceeded => "quota_exceeded",
        DriveRunFailure::StorageFull => "storage_full",
        DriveRunFailure::ReconnectNeeded => "reconnect_needed",
        DriveRunFailure::Disconnected => "disconnected",
        DriveRunFailure::TargetInVault => "target_in_vault",
        DriveRunFailure::TargetNotAFolder => "target_not_a_folder",
        DriveRunFailure::TreeChanged => "tree_changed",
        DriveRunFailure::AccountNotActive => "account_not_active",
        DriveRunFailure::ListingRefused => "listing_refused",
        DriveRunFailure::DriveTooLarge => "drive_too_large",
    }
}

const START_REQUEST: SchemaRef = SchemaRef {
    name: "GoogleDriveImportStart",
    build: || {
        json!({
            "type": "object",
            "required": ["target"],
            "additionalProperties": false,
            "properties": {
                "target": {
                    "type": "string",
                    "maxLength": MAX_TARGET,
                    "description": "The folder the Drive is copied into, as a path from the root (`Google Drive`, \
                                    `Imports/Drive`); missing folders are created; never a vault."
                },
                "folders": {
                    "type": "array",
                    "maxItems": MAX_FOLDERS,
                    "items": {"type": "string", "minLength": 1, "maxLength": MAX_FOLDER_ID},
                    "description": "Drive ids of the chosen folders; absent or empty: the whole Drive."
                },
                "include_shared": {
                    "type": "boolean",
                    "description": "Also copy the files others shared with the person, into `Shared with me`. Default \
                                    false."
                },
                "keep_in_sync": {
                    "type": "boolean",
                    "description": "After the copy, follow Drive's changes about once a minute: new and changed files \
                                    are copied, moves and renames followed, deletions kept here. Default true."
                }
            }
        })
    },
};

const ACT_REQUEST: SchemaRef = SchemaRef {
    name: "GoogleDriveImportAction",
    build: || {
        json!({
            "type": "object",
            "required": ["action"],
            "additionalProperties": false,
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["pause", "resume", "cancel", "sync_on", "sync_off"],
                    "description": "`pause`: planning or running. `resume`: paused. `cancel`: planning, running, \
                                    paused or syncing. `sync_off`: a syncing run is done; any other active run copies \
                                    to the end and is done. `sync_on`: an active run syncs after the copy; a done run \
                                    syncs again from where it stopped."
                }
            }
        })
    },
};

const DRIVE_RUN: SchemaRef = SchemaRef {
    name: "GoogleDriveImportRun",
    build: || {
        let count = || json!({"type": "integer", "format": "int64", "minimum": 0});
        json!({
            "type": "object",
            "required": [
                "id", "state", "failure", "choices", "files_total", "bytes_total", "free_bytes", "files_done",
                "bytes_done", "already_there", "skipped", "first_skipped", "started_at", "finished_at"
            ],
            "properties": {
                "id": {"type": "string", "format": "uuid"},
                "state": {
                    "type": "string",
                    "enum": ["planning", "running", "paused", "syncing", "done", "cancelled", "failed"],
                    "description": "`syncing`: copied, and following Drive's changes (Keep in sync); a change with \
                                    files to copy makes it `running` again."
                },
                "failure": {
                    "type": ["string", "null"],
                    "enum": [
                        "no_space", "quota_exceeded", "storage_full", "reconnect_needed", "disconnected",
                        "target_in_vault", "target_not_a_folder", "tree_changed", "account_not_active",
                        "listing_refused", "drive_too_large", null
                    ],
                    "description": "Set when `state` is `failed`. `no_space`: the new bytes (`bytes_total`) are more \
                                    than the free space (`free_bytes`). `listing_refused`: Google refused to list \
                                    the Drive; a new run lists again. `drive_too_large`: the Drive, with the files shared \
                                    with the person, has more than 500,000 items."
                },
                "choices": {
                    "type": "object",
                    "required": ["target", "folders", "include_shared", "keep_in_sync"],
                    "properties": {
                        "target": {"type": "string"},
                        "folders": {"type": "array", "items": {"type": "string"}},
                        "include_shared": {"type": "boolean"},
                        "keep_in_sync": {"type": "boolean"}
                    }
                },
                "files_total": count(),
                "bytes_total": count(),
                "free_bytes": {"type": ["integer", "null"], "format": "int64", "minimum": 0},
                "files_done": count(),
                "bytes_done": count(),
                "already_there": count(),
                "skipped": count(),
                "first_skipped": {
                    "type": "array",
                    "maxItems": DRIVE_PROGRESS_SKIPPED_MAX,
                    "items": {
                        "type": "object",
                        "required": ["path", "reason"],
                        "properties": {
                            "path": {"type": "string", "description": "From the run's target folder."},
                            "reason": {"type": "string"}
                        }
                    },
                    "description": "The first skipped files in the order of the plan; `skipped` counts them all."
                },
                "started_at": {"type": "string", "description": "RFC 3339 UTC."},
                "finished_at": {"type": ["string", "null"], "description": "RFC 3339 UTC."}
            }
        })
    },
};

const DRIVE_FOLDERS: SchemaRef = SchemaRef {
    name: "GoogleDriveFolderList",
    build: || {
        json!({
            "type": "object",
            "required": ["folders"],
            "properties": {
                "folders": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "required": ["id", "name"],
                        "properties": {
                            "id": {"type": "string", "description": "Google's id: the `parent` of the next step and \
                                                                     an item of a start's `folders`."},
                            "name": {"type": "string"}
                        }
                    },
                    "description": "Not in the trash, sorted by name."
                }
            }
        })
    },
};
