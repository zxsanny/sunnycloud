//! The data server commands (ADR-019, AZ-4521): `data-server run|release-freeze|keep-files` on a data server, and
//! `admin data-servers` and `admin key-gate-override` on the main server. One business call each on 21.

use contracts::{Actor, DataServerRunError, KeyDelivery, KeyDeliveryError};
use sc_error::ErrorCode;
use sc_observability::log_error;
use serde_json::{Map, Value};
use sunnycloud_data_server::{EnrolError, enrol};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::context::ServiceContext;
use crate::error::CliError;
use crate::exit::Exit;
use crate::outcome::{Class, Outcome};
use crate::root::{DataServerMachine, DataServers};

/// Runs until the process is told to stop; the first start joins with the setup's join code.
pub(crate) async fn run(
    services: &ServiceContext,
    cancel: CancellationToken,
) -> Result<Outcome, CliError> {
    let machine = services.get::<DataServerMachine>().await?;
    let roots = machine.enrolment_roots();
    let roots: Vec<&std::path::Path> = roots.iter().map(std::path::PathBuf::as_path).collect();
    let id = enrol(
        &machine.credentials,
        &machine.link,
        &machine.config.join_code_file(),
        &roots,
    )
    .await
    .map_err(enrol_failure)?;
    let role = machine.role(id).await?;
    role.run(cancel.cancelled()).await.map_err(run_failure)?;
    Ok(Outcome::success().field("data_server", id.to_string()))
}

/// `--yes` was checked before the handler ran.
pub(crate) async fn release_freeze(services: &ServiceContext) -> Result<Outcome, CliError> {
    let (machine, id) = enrolled(services).await?;
    let released = machine
        .role(id)
        .await?
        .release_freeze()
        .await
        .map_err(run_failure)?;
    Ok(Outcome::success()
        .field("data_server", id.to_string())
        .field("released", released))
}

pub(crate) async fn keep_files(services: &ServiceContext) -> Result<Outcome, CliError> {
    let (machine, id) = enrolled(services).await?;
    let kept = machine
        .role(id)
        .await?
        .keep_files()
        .await
        .map_err(run_failure)?;
    Ok(Outcome::success()
        .field("data_server", id.to_string())
        .field("kept", kept))
}

/// AC-5 of AZ-4517: every item a takeover would lack, or none; nothing is changed.
pub(crate) async fn check(services: &ServiceContext) -> Result<Outcome, CliError> {
    let (machine, id) = enrolled(services).await?;
    let missing = machine
        .role(id)
        .await?
        .missing()
        .await
        .map_err(run_failure)?;
    let rows: Vec<Value> = missing
        .iter()
        .map(|item| {
            let mut object = Map::new();
            object.insert("code".to_owned(), Value::from(item.code()));
            object.insert("detail".to_owned(), Value::from(item.to_string()));
            Value::Object(object)
        })
        .collect();
    let class = if missing.is_empty() {
        Class::Success
    } else {
        Class::Findings
    };
    Ok(Outcome::new(class)
        .field("data_server", id.to_string())
        .field("missing", rows))
}

pub(crate) async fn list(services: &ServiceContext) -> Result<Outcome, CliError> {
    let data_servers = services.get::<DataServers>().await?;
    let items = data_servers.board.status().await.map_err(|error| {
        log_error!("data server status not read", err = &error);
        internal("the data server status could not be read")
    })?;
    let rows: Vec<Value> = items.iter().map(row).collect();
    Ok(Outcome::success().field("data_servers", rows))
}

/// `--yes` was checked before the handler ran.
pub(crate) async fn key_gate_override(
    key_id: i16,
    services: &ServiceContext,
) -> Result<Outcome, CliError> {
    let data_servers = services.get::<DataServers>().await?;
    let gate = data_servers
        .key_delivery
        .override_gate(&Actor::Operator, key_id)
        .await
        .map_err(|error| match error {
            KeyDeliveryError::NotFound => CliError::Operator {
                code: ErrorCode::NotFound.as_str(),
                detail: format!("no master key {key_id}"),
                exit: Exit::Failed,
            },
            other => {
                log_error!("key gate not overridden", err = &other);
                internal("the key gate could not be overridden")
            }
        })?;
    let missing: Vec<Value> = gate
        .missing
        .iter()
        .map(|id| Value::from(id.to_string()))
        .collect();
    Ok(Outcome::success()
        .field("key_id", gate.key_id)
        .field("overridden", gate.overridden)
        .field("missing", missing))
}

async fn enrolled(
    services: &ServiceContext,
) -> Result<(std::sync::Arc<DataServerMachine>, Uuid), CliError> {
    let machine = services.get::<DataServerMachine>().await?;
    let enrolment = machine.credentials.enrolment().await.map_err(run_failure)?;
    let Some((id, _)) = enrolment else {
        return Err(not_enrolled());
    };
    Ok((machine, id))
}

fn row(item: &contracts::CopyStatusItem) -> Value {
    let mut object = Map::new();
    object.insert(
        "data_server".to_owned(),
        Value::from(item.data_server_id.to_string()),
    );
    object.insert("files_missing".to_owned(), Value::from(item.files_missing));
    object.insert("bytes_missing".to_owned(), Value::from(item.bytes_missing));
    object.insert(
        "waiting_for_key".to_owned(),
        Value::from(item.waiting_for_key),
    );
    object.insert(
        "database_lag_seconds".to_owned(),
        Value::from(item.database_lag_seconds),
    );
    object.insert("space_used".to_owned(), Value::from(item.space_used));
    object.insert("space_limit".to_owned(), Value::from(item.space_limit));
    object.insert(
        "last_contact_micros".to_owned(),
        Value::from(item.last_contact_at.map(|at| at.as_unix_micros())),
    );
    object.insert("release".to_owned(), Value::from(item.release.clone()));
    let alarms: Vec<Value> = item
        .alarms
        .iter()
        .map(|alarm| Value::from(alarm.code.name()))
        .collect();
    object.insert("alarms".to_owned(), Value::from(alarms));
    Value::Object(object)
}

fn enrol_failure(error: EnrolError) -> CliError {
    match error {
        EnrolError::NoJoinCode => not_enrolled(),
        EnrolError::Run(error) => run_failure(error),
    }
}

fn run_failure(error: DataServerRunError) -> CliError {
    let (code, detail) = match error {
        DataServerRunError::JoinRefused => (
            "join_refused",
            "the main server refused the join code: it is unknown, expired or used",
        ),
        DataServerRunError::Revoked => (
            "data_server_revoked",
            "the main server refused this data server's credential",
        ),
        DataServerRunError::MainUnreachable => {
            ("main_unreachable", "the main server could not be reached")
        }
        other => {
            log_error!("data server command failed", err = &other);
            return internal("the data server command failed");
        }
    };
    CliError::Operator {
        code,
        detail: detail.to_owned(),
        exit: Exit::Failed,
    }
}

fn not_enrolled() -> CliError {
    CliError::Operator {
        code: "not_enrolled",
        detail: "this data server is not enrolled: add it on the admin page and run its setup with the join code"
            .to_owned(),
        exit: Exit::Failed,
    }
}

fn internal(detail: &str) -> CliError {
    CliError::Operator {
        code: ErrorCode::Internal.as_str(),
        detail: detail.to_owned(),
        exit: Exit::Failed,
    }
}
