//! The OS watcher of one pair, reduced to "this path may have changed". Events get lost on every platform, so
//! nothing depends on them: a rescan finds the same changes later.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use notify::event::AccessKind;
use notify::{ErrorKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::Notify;

/// Above this many waiting paths a rescan is cheaper than looking at each one.
const MAX_WAITING: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchFault {
    /// Linux: `fs.inotify.max_user_watches` is used up.
    Limit,
    Failed,
}

#[derive(Debug, Default)]
pub struct Waiting {
    pub paths: HashSet<String>,
    /// Events were lost, or there were too many.
    pub rescan: bool,
    pub fault: Option<WatchFault>,
}

/// What the watcher thread leaves for the pair's task. A path waits here once, however often it changes.
#[derive(Clone, Debug, Default)]
pub struct Mailbox {
    inner: Arc<(Mutex<Waiting>, Notify)>,
}

impl Mailbox {
    /// Cancel-safe: anything left before or during the wait completes it.
    pub async fn filled(&self) {
        self.inner.1.notified().await;
    }

    pub fn take(&self) -> Waiting {
        std::mem::take(&mut *self.waiting())
    }

    pub fn hint(&self, path: String) {
        {
            let mut waiting = self.waiting();
            if waiting.rescan {
                return;
            }
            waiting.paths.insert(path);
            if waiting.paths.len() > MAX_WAITING {
                waiting.paths.clear();
                waiting.rescan = true;
            }
        }
        self.inner.1.notify_one();
    }

    pub fn lost_events(&self) {
        self.waiting().rescan = true;
        self.inner.1.notify_one();
    }

    pub fn fault(&self, fault: WatchFault) {
        self.waiting().fault = Some(fault);
        self.inner.1.notify_one();
    }

    fn waiting(&self) -> MutexGuard<'_, Waiting> {
        self.inner.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Watches `root` until the returned guard is dropped.
pub fn watch(root: &Path, mailbox: Mailbox) -> Result<Box<dyn Send>, WatchFault> {
    // macOS names what changed by its real location, whatever way the root was given.
    #[cfg(target_os = "macos")]
    let base: PathBuf = root.canonicalize().map_err(|error| {
        tracing::debug!(%error, "file watcher error");
        WatchFault::Failed
    })?;
    #[cfg(not(target_os = "macos"))]
    let base: PathBuf = root.to_owned();
    let mut watcher = RecommendedWatcher::new(
        move |event| deliver(&base, &mailbox, event),
        notify::Config::default().with_follow_symlinks(false),
    )
    .map_err(|e| fault_of(&e))?;
    // On a fault the watches made so far stay active and the other folders are silent: all go with `watcher`.
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(|e| fault_of(&e))?;
    Ok(Box::new(watcher))
}

fn deliver(root: &Path, mailbox: &Mailbox, event: notify::Result<Event>) {
    match event {
        Ok(event) if event.need_rescan() => mailbox.lost_events(),
        // An open changes nothing, and the daemon's own scans and reads cause it.
        Ok(event) if matches!(event.kind, EventKind::Access(AccessKind::Open(_))) => {}
        Ok(event) => event
            .paths
            .iter()
            .filter_map(|path| relative(root, path))
            .for_each(|path| mailbox.hint(path)),
        Err(error) => mailbox.fault(fault_of(&error)),
    }
}

/// `None` for the root itself and for a name that is not valid UTF-8, which cannot be synced.
fn relative(root: &Path, path: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = path
        .strip_prefix(root)
        .ok()?
        .iter()
        .map(|part| part.to_str())
        .collect();
    parts.filter(|p| !p.is_empty()).map(|p| p.join("/"))
}

fn fault_of(error: &notify::Error) -> WatchFault {
    if matches!(error.kind, ErrorKind::MaxFilesWatch) {
        return WatchFault::Limit;
    }
    tracing::debug!(%error, "file watcher error");
    WatchFault::Failed
}
