//! [`StandbyPorts`] over PostgreSQL's own programs, run by the data server process under its own account (decision
//! D26). The standby is a child process: no TCP listener (`listen_addresses=''`), a private socket folder, local
//! connections only (its own `hba_file`), a hot standby that refuses writes (AC-6). It connects to the main server
//! through the tunnel client's local port as the data server's replication login, with the password in a `passfile`
//! and the main database's certificates as `sslrootcert` (`sslmode=verify-ca`, D25), both in the state folder: libpq
//! reads them again at each connection, so a new password or certificate needs no reload.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use contracts::async_trait;
use sc_observability::log_warn;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

use super::keeper::{LocalStandby, SlotProbe, StandbyError, StandbyPorts};
use super::repo;
use crate::owner_files::{create_folder, read, remove, write_file};

const PASSFILE: &str = "replication.pgpass";
const LOCAL_HBA: &str = "standby_hba.conf";

/// Where the standby's programs, files and peer are; configuration.
#[derive(Debug, Clone)]
pub struct StandbySettings {
    /// PostgreSQL 18's programs (`/usr/lib/postgresql/18/bin` in the data server image).
    pub bin_dir: PathBuf,
    /// The copy itself; a base copy is taken into `<data_dir>.new` and renamed in place.
    pub data_dir: PathBuf,
    /// The standby's socket folder and its `hba_file`; owner-only.
    pub run_dir: PathBuf,
    /// This enrolment's state folder (`KeyBundleReceiver::state_folder`).
    pub state_folder: PathBuf,
    /// The tunnel client's local port.
    pub tunnel_port: u16,
    /// At least the main server's `max_connections` (a hot standby refuses to start below it).
    pub max_connections: u32,
}

pub struct PgStandby {
    settings: StandbySettings,
    child: Mutex<Option<Child>>,
}

impl PgStandby {
    pub fn new(settings: StandbySettings) -> Self {
        PgStandby {
            settings,
            child: Mutex::new(None),
        }
    }

    fn program(&self, name: &str) -> PathBuf {
        self.settings.bin_dir.join(name)
    }

    /// The login and slot names from the state folder; an error until the first bundle brought them.
    async fn names(&self) -> Result<(String, String), StandbyError> {
        let folder = self.settings.state_folder.clone();
        let read_names = move || -> io::Result<Option<(String, String)>> {
            let login = read(&folder, "replication_login")?;
            let slot = read(&folder, "replication_slot")?;
            Ok(login.zip(slot).and_then(|(login, slot)| {
                Some((
                    String::from_utf8(login).ok()?,
                    String::from_utf8(slot).ok()?,
                ))
            }))
        };
        tokio::task::spawn_blocking(read_names)
            .await
            .map_err(|error| failed("replication names not read", error))?
            .map_err(|error| failed("replication names not read", error))?
            .ok_or(StandbyError {
                what: "no key bundle with the replication names yet",
                source: None,
            })
    }

    /// Writes the passfile from the live password when it differs; `false` while no password is live yet. Run at every
    /// step, so a standby that reconnects after a rotation (D21) uses the new password.
    async fn refresh_passfile(&self) -> Result<bool, StandbyError> {
        let folder = self.settings.state_folder.clone();
        let write_passfile = move || -> io::Result<bool> {
            let Some(password) = read(&folder, "replication_password")? else {
                return Ok(false);
            };
            let escaped = String::from_utf8_lossy(&password)
                .replace('\\', "\\\\")
                .replace(':', "\\:");
            let line = format!("*:*:*:*:{escaped}\n");
            if read(&folder, PASSFILE)?.as_deref() != Some(line.as_bytes()) {
                write_file(&folder, PASSFILE, line.as_bytes())?;
            }
            Ok(true)
        };
        tokio::task::spawn_blocking(write_passfile)
            .await
            .map_err(|error| failed("passfile not written", error))?
            .map_err(|error| failed("passfile not written", error))
    }

    /// The connection to the main server through the tunnel, after writing the passfile from the live password.
    async fn conninfo(&self, login: &str) -> Result<String, StandbyError> {
        if !self.refresh_passfile().await? {
            return Err(StandbyError {
                what: "no live replication password yet",
                source: None,
            });
        }
        let state = &self.settings.state_folder;
        Ok(format!(
            "host=127.0.0.1 port={port} user={user} passfile={passfile} sslmode=verify-ca sslrootcert={root} \
             application_name=sunnycloud_standby",
            port = self.settings.tunnel_port,
            user = quoted(login),
            passfile = quoted_path(&state.join(PASSFILE)),
            root = quoted_path(&state.join("db_certificates.pem")),
        ))
    }

    async fn run_quietly(
        &self,
        what: &'static str,
        command: &mut Command,
    ) -> Result<(), StandbyError> {
        let status = command
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .status()
            .await
            .map_err(|error| failed(what, error))?;
        if status.success() {
            Ok(())
        } else {
            Err(StandbyError {
                what,
                source: Some(format!("exited with {status}").into()),
            })
        }
    }

    /// A fast shutdown of the standby, for the data server's own shutdown (otherwise the child is killed when the
    /// process ends, and the next start runs crash recovery).
    pub async fn shutdown(&self) -> Result<(), StandbyError> {
        self.stop().await
    }

    /// A base copy finished (its `standby.signal` is written last) but cut before it replaced the old one is put in
    /// place; `true` when a copy is in place.
    async fn copy_in_place(&self) -> bool {
        let data = self.settings.data_dir.clone();
        let finish = move || -> io::Result<bool> {
            if data.join("PG_VERSION").is_file() {
                return Ok(true);
            }
            let new = data.with_extension("new");
            if !new.join("standby.signal").is_file() {
                return Ok(false);
            }
            match std::fs::remove_dir_all(&data) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            std::fs::rename(&new, &data)?;
            Ok(true)
        };
        match tokio::task::spawn_blocking(finish).await {
            Ok(Ok(in_place)) => in_place,
            Ok(Err(error)) => {
                log_warn!("finished base copy not put in place", err = &error);
                false
            }
            Err(error) => {
                log_warn!("finished base copy not put in place", err = &error);
                false
            }
        }
    }

    /// A fast shutdown, waited for; nothing to do when the standby does not run.
    async fn stop(&self) -> Result<(), StandbyError> {
        let mut child = self.child.lock().await;
        let Some(running) = child.as_mut() else {
            return Ok(());
        };
        if running
            .try_wait()
            .map_err(|error| failed("standby state not read", error))?
            .is_none()
        {
            self.run_quietly(
                "standby not stopped",
                Command::new(self.program("pg_ctl"))
                    .arg("stop")
                    .arg("-D")
                    .arg(&self.settings.data_dir)
                    .args(["-m", "fast", "-w"]),
            )
            .await?;
            running
                .wait()
                .await
                .map_err(|error| failed("standby not stopped", error))?;
        }
        *child = None;
        Ok(())
    }
}

#[async_trait]
impl StandbyPorts for PgStandby {
    async fn local(&self) -> LocalStandby {
        if let Err(error) = self.refresh_passfile().await {
            log_warn!("replication passfile not refreshed", err = &error);
        }
        let has_copy = self.copy_in_place().await;
        let running = match self.child.lock().await.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => false,
        };
        let sample = if running {
            repo::local_sample(&self.settings.run_dir).await
        } else {
            None
        };
        LocalStandby {
            has_copy,
            running,
            sample,
        }
    }

    async fn slot(&self) -> SlotProbe {
        let Ok((login, slot)) = self.names().await else {
            return SlotProbe::Unreachable;
        };
        let Ok(conninfo) = self.conninfo(&login).await else {
            return SlotProbe::Unreachable;
        };
        repo::probe_slot(&self.program("psql"), &conninfo, &slot).await
    }

    async fn base_copy(&self) -> Result<(), StandbyError> {
        let (login, slot) = self.names().await?;
        let conninfo = self.conninfo(&login).await?;
        self.stop().await?;
        repo::drop_slot(&self.program("psql"), &conninfo, &slot).await?;
        let data = &self.settings.data_dir;
        let new = data.with_extension("new");
        remove_tree(&new).await?;
        self.run_quietly(
            "base copy not taken",
            Command::new(self.program("pg_basebackup"))
                .arg("-D")
                .arg(&new)
                .args([
                    "-X",
                    "stream",
                    "-C",
                    "-S",
                    &slot,
                    "--checkpoint=fast",
                    "-d",
                    &conninfo,
                ]),
        )
        .await?;
        let (new_copy, data_copy) = (new.clone(), data.clone());
        tokio::task::spawn_blocking(move || -> io::Result<()> {
            std::fs::write(new_copy.join("standby.signal"), b"")?;
            match std::fs::remove_dir_all(&data_copy) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            std::fs::rename(&new_copy, &data_copy)
        })
        .await
        .map_err(|error| failed("base copy not put in place", error))?
        .map_err(|error| failed("base copy not put in place", error))?;
        self.start().await
    }

    async fn start(&self) -> Result<(), StandbyError> {
        let (login, slot) = self.names().await?;
        let conninfo = self.conninfo(&login).await?;
        let run = self.settings.run_dir.clone();
        tokio::task::spawn_blocking(move || -> io::Result<()> {
            create_folder(&run)?;
            remove(&run, LOCAL_HBA)?;
            write_file(&run, LOCAL_HBA, b"local all all trust\n")
        })
        .await
        .map_err(|error| failed("standby files not written", error))?
        .map_err(|error| failed("standby files not written", error))?;
        let run = &self.settings.run_dir;
        let settings = [
            "listen_addresses=".to_owned(),
            format!("unix_socket_directories={}", run.display()),
            format!("hba_file={}", run.join(LOCAL_HBA).display()),
            "hot_standby=on".to_owned(),
            // A dated copy (AZ-4519) reads for minutes; without this, cleanup on the main server cancels it.
            "hot_standby_feedback=on".to_owned(),
            format!("max_connections={}", self.settings.max_connections),
            format!("primary_conninfo={conninfo}"),
            format!("primary_slot_name={slot}"),
            "ssl=off".to_owned(),
        ];
        let mut command = Command::new(self.program("postgres"));
        command.arg("-D").arg(&self.settings.data_dir);
        for setting in &settings {
            command.arg("-c").arg(setting);
        }
        let child = command
            .stdin(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|error| failed("standby not started", error))?;
        *self.child.lock().await = Some(child);
        Ok(())
    }
}

async fn remove_tree(path: &Path) -> Result<(), StandbyError> {
    match tokio::fs::remove_dir_all(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(failed("old base copy not removed", error)),
    }
}

/// A libpq connection value in single quotes.
fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}

fn quoted_path(path: &Path) -> String {
    quoted(&path.to_string_lossy())
}

fn failed(
    what: &'static str,
    error: impl std::error::Error + Send + Sync + 'static,
) -> StandbyError {
    StandbyError {
        what,
        source: Some(Box::new(error)),
    }
}
