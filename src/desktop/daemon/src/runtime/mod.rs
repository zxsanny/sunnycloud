//! The running daemon: makes every part once, connects them, and ends them in order.

mod account;
mod connector;
mod log;
#[cfg(all(test, target_os = "linux"))]
mod tests;

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;
use std::{env, io};

use ipc_schema::UpdateView;
use sc_clock::{CancellationToken, Clock, SystemClock};
use sc_config::{ClientSettings, ConfigError, ConfigSources, load};
use sync_core::SMALL_FILE_MAX;
use sync_core_proto::RetryPolicy;
use tokio::sync::watch;
use tracing::level_filters::LevelFilter;
use uuid::Uuid;

use crate::auth::token_store::{StoreLimits, SystemTokenStore, TokenStore};
use crate::auth::{LoginTiming, Session, SessionDeps, StoreCredentials, SystemBrowser};
use crate::autostart::SystemAutostart;
use crate::control::{Control, ControlSetup};
use crate::delete_guard::DeleteGuard;
use crate::local_changes::notice_wakes;
use crate::local_index::{IndexError, LocalIndexStore};
use crate::pair_worker::WorkerSetup;
use crate::pairs::{PairConfig, Pairs, PairsSetup};
use crate::platform_fs::SystemFs;
use crate::tray::{Ended, Tray};
use account::SignedIn;
use connector::HttpConnector;

const APP_DIR: &str = "sunnycloud";
const LOCK_FILE: &str = "daemon.lock";
const SETTINGS_PROGRAM: &str = "sunnycloud-settings";
/// There is one account per user of this computer, so its token has one fixed name in the token store.
const ACCOUNT: Uuid = Uuid::nil();
const LOG_LEVEL_VARIABLE: &str = "SUNNYCLOUD_LOG_LEVEL";
/// What is still going after that is ended as by a crash, which every part stands.
const END_LIMIT: Duration = Duration::from_secs(2);
const GATHER: Duration = Duration::from_millis(500);
const ROOT_RETRY: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
enum StartError {
    #[error("there is no folder for the state of the daemon")]
    NoStateDir,
    #[error("another daemon of this user is running")]
    Running,
    #[error("the state folder cannot be used: {0}")]
    StateDir(#[from] io::Error),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Index(#[from] IndexError),
}

/// The whole program.
pub fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    return if env::args().nth(1).as_deref() == Some(crate::autostart::AT_SIGN_IN) {
        open_at_sign_in()
    } else {
        crate::main_thread::run_beside(run_to_the_end)
    };
    #[cfg(not(target_os = "macos"))]
    ExitCode::from(run_to_the_end())
}

#[cfg(target_os = "macos")]
fn open_at_sign_in() -> ExitCode {
    match crate::autostart::open_application() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // The system keeps what the agent prints.
            eprintln!("the daemon is not started: {error}");
            ExitCode::FAILURE
        }
    }
}

/// The exit code of the program.
fn run_to_the_end() -> u8 {
    match start() {
        Ok(()) => 0,
        // Not a failure: the system would start it again and again.
        Err(error @ StartError::Running) => {
            eprintln!("{error}");
            0
        }
        Err(error) => {
            tracing::error!(%error, "the daemon cannot start");
            eprintln!("the daemon cannot start: {error}");
            1
        }
    }
}

fn start() -> Result<(), StartError> {
    let dir = state_dir().ok_or(StartError::NoStateDir)?.join(APP_DIR);
    make_private(&dir)?;
    let _only_one = lock(&dir)?;
    log::init(&dir, log_level())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .on_thread_start(crate::thread_priority::lower)
        .build()?;
    let result = runtime.block_on(run(&dir));
    runtime.shutdown_timeout(END_LIMIT);
    result
}

async fn run(dir: &Path) -> Result<(), StartError> {
    let sources = sources();
    let settings = load::<ClientSettings>(&sources)?;
    let index = Arc::new(open_index(dir)?);
    let shutdown = CancellationToken::new();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock::with_shutdown(shutdown.clone()));

    let store: Arc<dyn TokenStore> = Arc::new(SystemTokenStore::new(StoreLimits::default()));
    let session = Arc::new(Session::new(SessionDeps {
        store: Arc::clone(&store),
        account: ACCOUNT,
        browser: Arc::new(SystemBrowser),
        clock: Arc::clone(&clock),
        timing: LoginTiming::default(),
    }));
    let threshold = u32::try_from(settings.desktop_mass_delete_threshold).unwrap_or(u32::MAX);
    let threshold = NonZeroU32::new(threshold).unwrap_or(NonZeroU32::MIN);
    let guard = Arc::new(DeleteGuard::new(Arc::clone(&index), threshold));
    let fs = Arc::new(SystemFs::new());
    let (resumed, wakes) = watch::channel(None);
    let pairs = Arc::new(Pairs::new(PairsSetup {
        fs: Arc::clone(&fs),
        index: Arc::clone(&index),
        guard: Arc::clone(&guard),
        clock: Arc::clone(&clock),
        session: Arc::clone(&session),
        config: pair_config(&settings),
        resumed: wakes,
    }));
    let program = env::current_exe()?;
    let (ready, update) = watch::channel(None);
    let setup = ControlSetup {
        fs,
        index: Arc::clone(&index),
        guard,
        clock: Arc::clone(&clock),
        session: Arc::clone(&session),
        pairs: Arc::clone(&pairs),
        autostart: Arc::new(SystemAutostart::new(program.clone())),
        update,
    };
    let connector = HttpConnector {
        sources,
        credentials: Arc::new(StoreCredentials::new(store, ACCOUNT)),
    };
    let control = Arc::new(Control::new(setup, connector)?);
    // A refusal is in the log. Sync goes on without the settings window.
    let ipc = crate::ipc::start(Arc::clone(&control)).await.ok();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "the daemon runs");

    let signed_in = SignedIn {
        control: Arc::clone(&control),
        session,
        index: Arc::clone(&index),
        pairs: Arc::clone(&pairs),
        clock: Arc::clone(&clock),
        retry: RetryPolicy {
            base: settings.sync_retry_base.get(),
            max: settings.sync_retry_max.get(),
            max_attempts_per_block: 1,
        },
    };
    let parts = async {
        tokio::join!(
            signed_in.run(),
            control.run(),
            notice_wakes(Arc::clone(&clock), settings.desktop_wake_gap.get(), resumed),
            look_for_updates(Arc::clone(&index), dir, Arc::clone(&clock), &ready),
        )
    };
    tokio::select! {
        _ = parts => {}
        () = quit_in_tray(&control, &program) => tracing::info!("ended in the tray"),
        () = told_to_end() => tracing::info!("ended by the system"),
    }

    shutdown.cancel();
    pairs.stop_all();
    if let Some(ipc) = ipc
        && let Ok(Err(error)) = tokio::time::timeout(END_LIMIT, ipc.shutdown()).await
    {
        tracing::warn!(%error, "the endpoint was not removed");
    }
    Ok(())
}

fn pair_config(settings: &ClientSettings) -> PairConfig {
    let settle = settings.desktop_settle.get();
    PairConfig {
        settle,
        rescan_interval: settings.desktop_rescan_interval.get(),
        root_retry: ROOT_RETRY,
        access_probe: cfg!(target_os = "macos")
            .then(|| settings.desktop_macos_permission_probe.get()),
        worker: WorkerSetup {
            pair_id: 0,
            small_file_max: SMALL_FILE_MAX,
            sparse_warn_bytes: settings.desktop_sparse_warn_bytes.bytes(),
            gather: GATHER,
            // Longer than it takes one deleted file to be noticed after the other.
            delete_quiet: settle * 2,
            retry_base: settings.sync_retry_base.get(),
            retry_max: settings.sync_retry_max.get(),
            lock_retry_initial: settings.desktop_lock_retry_initial.get(),
            lock_retry_max: settings.desktop_lock_retry_max.get(),
        },
    }
}

/// The index is no truth: without it every pair is added again and compared, and nothing is deleted.
fn open_index(dir: &Path) -> Result<LocalIndexStore, IndexError> {
    match LocalIndexStore::open(dir) {
        Err(error @ IndexError::IndexCorrupt) => {
            tracing::error!(%error, "a new index is begun; the folders have to be added again");
            LocalIndexStore::rebuild(dir)
        }
        opened => opened,
    }
}

/// The environment, with what this build is.
fn sources() -> ConfigSources {
    let given = env::vars_os().filter_map(|(name, value)| {
        let (name, value) = (name.into_string().ok()?, value.into_string().ok()?);
        Some((name, value))
    });
    let mut env: BTreeMap<String, String> = given.collect();
    for (name, value) in [
        ("SUNNYCLOUD_SYNC_CLIENT_FAMILY", "desktop"),
        ("SUNNYCLOUD_SYNC_CLIENT_VERSION", env!("CARGO_PKG_VERSION")),
    ] {
        env.insert(name.to_owned(), value.to_owned());
    }
    ConfigSources {
        env,
        ..ConfigSources::default()
    }
}

fn log_level() -> LevelFilter {
    let level = env::var(LOG_LEVEL_VARIABLE).ok();
    let level = level.and_then(|level| level.parse().ok());
    level.unwrap_or(LevelFilter::INFO)
}

#[cfg(target_os = "linux")]
fn state_dir() -> Option<PathBuf> {
    crate::auth::token_store::default_state_dir()
}

#[cfg(target_os = "macos")]
fn state_dir() -> Option<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME")?);
    home.is_absolute()
        .then(|| home.join("Library/Application Support"))
}

#[cfg(windows)]
fn state_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA")?);
    dir.is_absolute().then_some(dir)
}

#[cfg(unix)]
fn make_private(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;

    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// The folder above belongs to the user alone.
#[cfg(windows)]
fn make_private(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)
}

/// Two daemons on one index would undo each other's work. The system ends the lock with the process.
#[cfg(unix)]
fn lock(dir: &Path) -> Result<File, StartError> {
    use rustix::fs::{FlockOperation, flock};

    let file = File::create(dir.join(LOCK_FILE))?;
    match flock(&file, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(file),
        Err(rustix::io::Errno::WOULDBLOCK) => Err(StartError::Running),
        Err(error) => Err(io::Error::from(error).into()),
    }
}

#[cfg(windows)]
fn lock(dir: &Path) -> Result<File, StartError> {
    use std::os::windows::fs::OpenOptionsExt;

    use windows_sys::Win32::Foundation::ERROR_SHARING_VIOLATION;

    let alone = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .share_mode(0)
        .open(dir.join(LOCK_FILE));
    alone.map_err(|error| match error.raw_os_error() {
        Some(code) if code == ERROR_SHARING_VIOLATION as i32 => StartError::Running,
        _ => error.into(),
    })
}

/// Completes when the user ends the daemon in the tray.
async fn quit_in_tray<C: crate::control::Connect>(
    control: &Arc<Control<SystemFs, C>>,
    program: &Path,
) {
    if control.wants_tray().await {
        let settings = format!("{SETTINGS_PROGRAM}{}", env::consts::EXE_SUFFIX);
        let tray = Tray {
            control: Arc::clone(control),
            settings: program.with_file_name(settings),
        };
        match tray.run().await {
            Ended::Quit => return,
            Ended::NoTray => {}
        }
    }
    std::future::pending().await
}

#[cfg(unix)]
async fn told_to_end() {
    use tokio::signal::unix::{SignalKind, signal};

    let signals = signal(SignalKind::terminate())
        .and_then(|terminate| Ok((terminate, signal(SignalKind::interrupt())?)));
    match signals {
        Ok((mut terminate, mut interrupt)) => {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt.recv() => {}
            }
        }
        Err(error) => {
            tracing::warn!(%error, "a request to end is not noticed");
            std::future::pending().await
        }
    }
}

#[cfg(windows)]
async fn told_to_end() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        tracing::warn!(%error, "a request to end is not noticed");
        std::future::pending::<()>().await;
    }
}

#[cfg(not(any(test, feature = "test-update-trust")))]
async fn look_for_updates(
    index: Arc<LocalIndexStore>,
    dir: &Path,
    clock: Arc<dyn Clock>,
    ready: &watch::Sender<Option<UpdateView>>,
) {
    use crate::updater::{Updater, UpdaterConfig};

    match Updater::new(index, dir, clock, UpdaterConfig::default()) {
        Ok(updater) => updater.run(ready).await,
        Err(error) => tracing::error!(%error, "there are no updates"),
    }
}

/// A test build has no release source.
#[cfg(any(test, feature = "test-update-trust"))]
async fn look_for_updates(
    _index: Arc<LocalIndexStore>,
    _dir: &Path,
    _clock: Arc<dyn Clock>,
    _ready: &watch::Sender<Option<UpdateView>>,
) {
}
