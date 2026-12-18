//! [`DatedCopyPorts`] with PostgreSQL's own programs: `pg_dump` (custom format) of the replica over the standby's
//! private socket, read back whole with `pg_restore -f /dev/null`, then made 0600 and renamed to `copy-<unix µs>.dump`. The folder is
//! the data server's own (0700 when created here), so the copies are readable by its account only. Reading never writes to
//! the replica.

use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Stdio;

use contracts::async_trait;
use sc_clock::Timestamp;
use tokio::process::Command;

use super::{DatedCopyError, DatedCopyPorts};
use crate::owner_files::create_folder;

const PREFIX: &str = "copy-";
const SUFFIX: &str = ".dump";

pub struct PgDatedCopies {
    /// PostgreSQL 18's programs.
    bin_dir: PathBuf,
    /// The standby's socket folder (`StandbySettings::run_dir`).
    socket_dir: PathBuf,
    /// The replicated database's name (`sunnycloud`).
    database: String,
    folder: PathBuf,
}

impl PgDatedCopies {
    pub fn new(bin_dir: PathBuf, socket_dir: PathBuf, database: String, folder: PathBuf) -> Self {
        PgDatedCopies {
            bin_dir,
            socket_dir,
            database,
            folder,
        }
    }

    fn path(&self, at: Timestamp) -> PathBuf {
        self.folder
            .join(format!("{PREFIX}{}{SUFFIX}", at.as_unix_micros()))
    }

    async fn run(&self, what: &'static str, command: &mut Command) -> Result<(), DatedCopyError> {
        let status = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .kill_on_drop(true)
            .status()
            .await
            .map_err(|error| failed(what, error))?;
        if status.success() {
            Ok(())
        } else {
            Err(DatedCopyError {
                what,
                source: Some(format!("exited with {status}").into()),
            })
        }
    }
}

#[async_trait]
impl DatedCopyPorts for PgDatedCopies {
    async fn list(&self) -> Result<Vec<Timestamp>, DatedCopyError> {
        let folder = self.folder.clone();
        let read = move || -> io::Result<Vec<Timestamp>> {
            create_folder(&folder)?;
            let mut copies = Vec::new();
            for entry in std::fs::read_dir(&folder)? {
                let name = entry?.file_name();
                let micros = name
                    .to_str()
                    .and_then(|name| name.strip_prefix(PREFIX))
                    .and_then(|name| name.strip_suffix(SUFFIX))
                    .and_then(|micros| micros.parse::<i64>().ok());
                if let Some(micros) = micros {
                    copies.push(Timestamp::from_unix_micros(micros));
                }
            }
            Ok(copies)
        };
        tokio::task::spawn_blocking(read)
            .await
            .map_err(|error| failed("dated copies not listed", error))?
            .map_err(|error| failed("dated copies not listed", error))
    }

    async fn take(&self, at: Timestamp) -> Result<(), DatedCopyError> {
        let partial = self.folder.join("taking.partial");
        remove_file(&partial).await?;
        let taken = async {
            self.run(
                "dated copy not taken",
                Command::new(self.bin_dir.join("pg_dump"))
                    .args(["-Fc", "-h"])
                    .arg(&self.socket_dir)
                    .args(["-U", "postgres", "-d", &self.database, "-f"])
                    .arg(&partial),
            )
            .await?;
            // Reads every block of the archive back, writing the script to nowhere: no database is touched.
            self.run(
                "dated copy not read back",
                Command::new(self.bin_dir.join("pg_restore"))
                    .args(["-f", "/dev/null"])
                    .arg(&partial),
            )
            .await?;
            tokio::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o600))
                .await
                .map_err(|error| failed("dated copy not kept", error))?;
            tokio::fs::rename(&partial, self.path(at))
                .await
                .map_err(|error| failed("dated copy not kept", error))
        }
        .await;
        if taken.is_err() {
            remove_file(&partial).await?;
        }
        taken
    }

    async fn remove(&self, at: Timestamp) -> Result<(), DatedCopyError> {
        remove_file(&self.path(at)).await
    }
}

async fn remove_file(path: &std::path::Path) -> Result<(), DatedCopyError> {
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(failed("dated copy not removed", error)),
    }
}

fn failed(
    what: &'static str,
    error: impl std::error::Error + Send + Sync + 'static,
) -> DatedCopyError {
    DatedCopyError {
        what,
        source: Some(Box::new(error)),
    }
}
