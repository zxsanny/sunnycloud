//! `storage-machine run` (AZ-4743): the program on a computer that lends disk space. It builds no database, key or
//! main server service.

use std::io::ErrorKind;
use std::path::Path;
use std::sync::Arc;

use sc_observability::log_warn;
use sunnycloud_data_server::{
    Ended, HttpLenderLink, JoinError, Lender, LenderConfig, LentStore, LinkError, ReadingChannel,
};
use tokio_util::sync::CancellationToken;

use crate::command_config::ServeSettings;
use crate::context::ServiceContext;
use crate::error::CliError;
use crate::exit::Exit;
use crate::outcome::Outcome;
use crate::root::failed;

/// Runs until the process is told to stop. A computer that was removed, or has not joined, waits for that without
/// doing anything: the setup's container would only start it again and again.
pub(crate) async fn run(
    services: &ServiceContext,
    cancel: CancellationToken,
) -> Result<Outcome, CliError> {
    let config = LenderConfig::from_settings(&*services.get::<ServeSettings>().await?);
    let root = config.root().to_path_buf();
    let store = tokio::task::spawn_blocking(move || LentStore::open(&root))
        .await
        .map_err(|error| failed("the lent folder", error))?
        .map_err(|error| failed("the lent folder", error))?;
    let Some(token) = token(&config, &store).await? else {
        log_warn!(
            "this folder has no token and no join code: if its disk is mounted, run the setup again with a new code",
            err_code = "not_joined"
        );
        cancel.cancelled().await;
        return Ok(Outcome::success().field("joined", false));
    };
    let store = Arc::new(store);
    let reading = ReadingChannel::new(config.server_url(), token.clone(), Arc::clone(&store))
        .map_err(|error| failed("the reading connection", error))?;
    let link = HttpLenderLink::new(config.server_url(), token)
        .map_err(|error| failed("the link to the main server", error))?;
    let lender = Lender::new(Arc::new(link), store, config.settings());
    let ended = tokio::select! {
        ended = lender.run(cancel.cancelled()) => ended,
        never = reading.run() => match never {},
    };
    if ended == Ended::Removed {
        cancel.cancelled().await;
    }
    Ok(Outcome::success()
        .field("joined", true)
        .field("removed", ended == Ended::Removed))
}

/// The token of an earlier join, or a join with the code the setup left. A code always wins: it is there because the
/// setup was run again.
async fn token(config: &LenderConfig, store: &LentStore) -> Result<Option<String>, CliError> {
    let file = config.join_code_file();
    if let Some(code) = join_code(&file).await? {
        let token = HttpLenderLink::join(config.server_url(), &code)
            .await
            .map_err(join_failure)?;
        store
            .keep_token(&token)
            .map_err(|error| failed("the computer's token", error))?;
        tokio::fs::remove_file(&file)
            .await
            .map_err(|error| failed("the join code file", error))?;
        return Ok(Some(token));
    }
    store
        .token()
        .map_err(|error| failed("the computer's token", error))
}

async fn join_code(file: &Path) -> Result<Option<String>, CliError> {
    match tokio::fs::read_to_string(file).await {
        Ok(code) => Ok(Some(code.trim().to_owned()).filter(|code| !code.is_empty())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(failed("the join code file", error)),
    }
}

fn join_failure(error: JoinError) -> CliError {
    match error {
        JoinError::Link(LinkError::Refused) => CliError::Operator {
            code: "join_refused",
            detail: "the main server refused the join code (it works once, for 15 minutes); get a new one on the Account page"
                .to_owned(),
            exit: Exit::Failed,
        },
        JoinError::Link(LinkError::Unreachable) => CliError::Operator {
            code: "main_unreachable",
            detail: "the main server could not be reached from this computer; check its internet connection"
                .to_owned(),
            exit: Exit::Failed,
        },
        error => failed("the join", error),
    }
}
