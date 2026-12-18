//! The first start of a data server (D9): an enrolment kept from an earlier start is used as it is; otherwise the join
//! code the setup left in its file is exchanged once over the link, the file is removed, and the folders of any
//! earlier enrolment are cleared.

use std::io::ErrorKind;
use std::path::Path;

use contracts::DataServerRunError;
use sc_observability::log_info;
use uuid::Uuid;

use crate::credentials::DataServerCredentials;
use crate::fault;
use crate::main_link::MainLink;
use crate::removal::clear_old_enrolments;

#[derive(Debug, thiserror::Error)]
pub enum EnrolError {
    /// Not enrolled and no join code left by the setup: the admin adds the data server and the setup is run again
    /// with its join code.
    #[error("this data server is not enrolled and has no join code")]
    NoJoinCode,
    #[error(transparent)]
    Run(#[from] DataServerRunError),
}

/// This data server's id: the kept enrolment, or a join with the code in `join_code_file`. `roots` are the folders
/// holding one subfolder per enrolment (state, staging, book), cleared of other enrolments after a join.
pub async fn enrol(
    credentials: &DataServerCredentials,
    link: &MainLink,
    join_code_file: &Path,
    roots: &[&Path],
) -> Result<Uuid, EnrolError> {
    if let Some((id, _)) = credentials.enrolment().await? {
        return Ok(id);
    }
    let code = match tokio::fs::read_to_string(join_code_file).await {
        Ok(code) => code.trim().to_owned(),
        Err(error) if error.kind() == ErrorKind::NotFound => return Err(EnrolError::NoJoinCode),
        Err(error) => return Err(unexpected("join code not read", error).into()),
    };
    if code.is_empty() {
        return Err(EnrolError::NoJoinCode);
    }
    let id = link.join(&code).await?;
    match tokio::fs::remove_file(join_code_file).await {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(unexpected("used join code not removed", error).into()),
    }
    let roots: Vec<std::path::PathBuf> = roots.iter().map(|root| root.to_path_buf()).collect();
    tokio::task::spawn_blocking(move || {
        let roots: Vec<&Path> = roots.iter().map(std::path::PathBuf::as_path).collect();
        clear_old_enrolments(id, &roots)
    })
    .await
    .map_err(|error| unexpected("old enrolments not cleared", std::io::Error::other(error)))?
    .map_err(|error| unexpected("old enrolments not cleared", error))?;
    log_info!("data server joined");
    Ok(id)
}

fn unexpected(what: &'static str, error: std::io::Error) -> DataServerRunError {
    DataServerRunError::Unexpected(fault::caused(what, None, error))
}
