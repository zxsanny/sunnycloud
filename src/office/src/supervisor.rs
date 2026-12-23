//! Takes connections and gives each an engine process of its own.

use std::fs::{self, Permissions};
use std::io::{self, Read};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, PermissionsExt, chown};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use office_shared::LONGEST_NAME;
use sc_observability::{log_error, log_warn};

use crate::MEMORY;
use crate::config::OfficeConfig;
use crate::engine::kind_of;
use crate::error::OfficeError;
use crate::family::{Family, is_descendant};
use crate::sys::{become_subreaper, hung_up, memory_of, peer_of};

/// The server's group connects; nobody else on the machine does.
const SOCKET_MODE: u32 = 0o660;
/// Engines at once: the most open files of the server, a check for some of them, and some to spare.
const MOST_ENGINES: usize = 100;
/// The server names the engine at once.
const NAME_WAIT: Duration = Duration::from_secs(5);
/// How soon a dead engine, or one that takes too much memory, is seen.
const LOOK: Duration = Duration::from_millis(100);
const ACCEPT_PAUSE: Duration = Duration::from_millis(200);

/// Binds the socket, in place of one a previous run left.
pub fn bind(config: &OfficeConfig) -> Result<UnixListener, OfficeError> {
    remove_stale(&config.socket)?;
    let listener =
        UnixListener::bind(&config.socket).map_err(OfficeError::io("bind the socket"))?;
    if let Some(gid) = config.gid {
        chown(&config.socket, None, Some(gid))
            .map_err(OfficeError::io("give the socket its group"))?;
    }
    fs::set_permissions(&config.socket, Permissions::from_mode(SOCKET_MODE))
        .map_err(OfficeError::io("set the socket's mode"))?;
    Ok(listener)
}

fn remove_stale(path: &Path) -> Result<(), OfficeError> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_socket() => {
            fs::remove_file(path).map_err(OfficeError::io("remove the old socket"))
        }
        Ok(_) => Err(OfficeError::NotASocket),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(OfficeError::io("look at the socket path")(error)),
    }
}

/// Starts one engine and lets it end, to learn whether this machine can shut one off.
pub fn try_engine(program: &Path) -> Result<(), OfficeError> {
    become_subreaper().map_err(OfficeError::io("take over what engines leave behind"))?;
    let ended = Command::new(program)
        .args(["--engine", office_shared::CHECK])
        .env_clear()
        .stdin(Stdio::null())
        .output()
        .map_err(OfficeError::io("start an engine"))?;
    if ended.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&ended.stderr);
    Err(OfficeError::NoEngine(format!(
        "{} {}",
        ended.status,
        why.trim()
    )))
}

/// Serves connections for as long as the process lives. `program` is this program itself: it is started once more for
/// every engine, as `<program> --engine <name>`.
pub fn serve(listener: &UnixListener, program: &Path) {
    let running = Arc::new(AtomicUsize::new(0));
    let family = Family::default();
    loop {
        let connection = match listener.accept() {
            Ok((connection, _)) => connection,
            Err(error) => {
                log_error!("a connection was not taken", err = &error);
                thread::sleep(ACCEPT_PAUSE);
                continue;
            }
        };
        let place = Place::take(&running);
        if running.load(Ordering::SeqCst) > MOST_ENGINES {
            log_warn!("an office engine was not started: too many are running");
            continue;
        }
        let program = program.to_owned();
        let family = family.clone();
        let started = thread::Builder::new().spawn(move || {
            let _place = place;
            if let Err(error) = attend(connection, &program, &family) {
                log_warn!("an office engine did not run", err = &error);
            }
        });
        if let Err(error) = started {
            log_error!("an office engine was not started", err = &error);
        }
    }
}

struct Place(Arc<AtomicUsize>);

impl Place {
    fn take(running: &Arc<AtomicUsize>) -> Self {
        running.fetch_add(1, Ordering::SeqCst);
        Place(Arc::clone(running))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{engine}: {end}")]
struct Died {
    engine: String,
    end: End,
}

#[derive(Debug, thiserror::Error)]
enum End {
    #[error("the server hung up")]
    HungUp,
    #[error("ended with {0}")]
    Itself(ExitStatus),
    #[error("took too much memory")]
    Memory,
}

/// One connection from its first line to its end. The server hangs up: the engine is ended. The engine ends: the
/// connection is closed, which is how the server learns of it.
fn attend(connection: UnixStream, program: &Path, family: &Family) -> io::Result<()> {
    let Some(engine) = read_name(&connection)? else {
        return Ok(());
    };
    if kind_of(&engine).is_none() {
        return Err(io::Error::other("no such engine"));
    }
    if is_descendant(peer_of(connection.as_fd())?) {
        return Err(io::Error::other("asked for by an engine"));
    }
    let end = || connection.try_clone().map(OwnedFd::from).map(Stdio::from);
    let mut command = Command::new(program);
    command
        .args(["--engine", &engine])
        .env_clear()
        .stdin(end()?)
        .stdout(end()?)
        .stderr(Stdio::null());
    let mut child = family.start(&mut command)?;
    // It holds this program's copies of the connection.
    drop(command);
    let ended = follow(&connection, &mut child);
    family.end(&mut child)?;
    match ended? {
        End::HungUp => {}
        End::Itself(status) if status.success() => {}
        end => log_warn!("an office engine died", err = &Died { engine, end }),
    }
    Ok(())
}

/// Waits for the first reason to end the engine.
fn follow(connection: &UnixStream, child: &mut Child) -> io::Result<End> {
    loop {
        if hung_up(connection.as_fd(), LOOK)? {
            return Ok(End::HungUp);
        }
        if let Some(status) = child.try_wait()? {
            return Ok(End::Itself(status));
        }
        if memory_of(child.id()).is_some_and(|memory| memory > MEMORY) {
            return Ok(End::Memory);
        }
    }
}

/// `None` when nothing comes: a look whether the runner is there.
fn read_name(mut connection: &UnixStream) -> io::Result<Option<String>> {
    connection.set_read_timeout(Some(NAME_WAIT))?;
    let mut name = Vec::new();
    loop {
        // One byte at a time: what follows the line is for the engine.
        let mut byte = [0];
        if connection.read(&mut byte)? == 0 {
            return Ok(None);
        }
        match byte {
            [b'\n'] => break,
            _ if name.len() + 1 == LONGEST_NAME => return Err(io::ErrorKind::InvalidData.into()),
            [byte] => name.push(byte),
        }
    }
    connection.set_read_timeout(None)?;
    String::from_utf8(name)
        .map(Some)
        .map_err(|_| io::ErrorKind::InvalidData.into())
}
