use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ipc_schema::SkipReason;
use sc_clock::{Clock, MonotonicInstant};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinError;

use super::rejected;
use super::rules::Rules;
use super::scanner::{self, ScanReport, is_folder, observed};
use super::settler::{Observed, Settler};
use super::watcher::{self, Mailbox, WatchFault};
use crate::local_index::{IndexError, LocalIndexStore};
use crate::platform_fs::{FsError, PlatformFs};

/// Why a pair has no watcher and lives on rescans alone. The watcher is tried again at every rescan interval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Degraded {
    /// Linux: `fs.inotify.max_user_watches` is used up.
    WatchLimit,
    /// Network shares do not report what other computers change.
    NetworkShare,
    /// The watcher failed twice within one rescan interval, or did not start.
    WatcherFailed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontStatus {
    pub degraded: Option<Degraded>,
    pub rescans: u64,
    /// What is on disk and never synced, by path.
    pub skipped: Arc<BTreeMap<String, SkipReason>>,
    /// What is on disk under a name the server does not accept. It is synced once it has another name.
    pub rejected: Arc<BTreeSet<String>>,
    /// Names that are not valid UTF-8, seen by the last rescan.
    pub unrepresentable: u64,
}

pub struct FrontSetup {
    pub pair_id: i64,
    pub root: PathBuf,
    pub settle: Duration,
    pub rescan_interval: Duration,
}

pub(super) type StartWatch = fn(&std::path::Path, Mailbox) -> Result<Box<dyn Send>, WatchFault>;

/// The local-change front end of one pair. [`Self::run`] ends when the clock shuts down or when the receiver of
/// settled paths, the rules sender or the wake sender is gone.
pub struct LocalChanges<F: PlatformFs> {
    fs: Arc<F>,
    index: Arc<LocalIndexStore>,
    clock: Arc<dyn Clock>,
    setup: FrontSetup,
    rules: watch::Receiver<Arc<Rules>>,
    resumed: watch::Receiver<Option<MonotonicInstant>>,
    settled: mpsc::Sender<String>,
    status: watch::Sender<FrontStatus>,
    start_watch: StartWatch,
    mailbox: Mailbox,
    watch: Option<Box<dyn Send>>,
    failures: u32,
    root: Option<Arc<F::Dir>>,
    settler: Settler,
    /// Folders that appeared: files put into one before its watch existed sent no event.
    new_folders: BTreeMap<String, MonotonicInstant>,
    /// Files that are only in a cloud, as last logged.
    evicted: usize,
}

/// Why `run` ended.
struct Stopped;

impl<F: PlatformFs + 'static> LocalChanges<F> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        fs: Arc<F>,
        index: Arc<LocalIndexStore>,
        clock: Arc<dyn Clock>,
        setup: FrontSetup,
        rules: watch::Receiver<Arc<Rules>>,
        resumed: watch::Receiver<Option<MonotonicInstant>>,
        settled: mpsc::Sender<String>,
    ) -> Self {
        let settler = Settler::new(setup.settle);
        Self {
            fs,
            index,
            clock,
            setup,
            rules,
            resumed,
            settled,
            status: watch::Sender::default(),
            start_watch: watcher::watch,
            mailbox: Mailbox::default(),
            watch: None,
            failures: 0,
            root: None,
            settler,
            new_folders: BTreeMap::new(),
            evicted: 0,
        }
    }

    #[cfg(test)]
    pub(super) fn with_watch(mut self, start_watch: StartWatch, mailbox: Mailbox) -> Self {
        self.start_watch = start_watch;
        self.mailbox = mailbox;
        self
    }

    pub fn status(&self) -> watch::Receiver<FrontStatus> {
        self.status.subscribe()
    }

    pub async fn run(mut self) {
        // The watcher goes first: a change during the first scan is then seen by one of the two.
        self.start_watcher().await;
        let Err(Stopped) = self.serve().await;
    }

    async fn serve(&mut self) -> Result<Infallible, Stopped> {
        let mut scanned_at = self.rescan().await;
        loop {
            let next_rescan = scanned_at
                .checked_add(self.setup.rescan_interval)
                .ok_or(Stopped)?;
            let wake_at = [
                self.settler.next_due(),
                self.new_folders.values().min().copied(),
            ]
            .into_iter()
            .flatten()
            .fold(next_rescan, MonotonicInstant::min);
            let mut rescan = false;
            tokio::select! {
                slept = self.clock.sleep_until_monotonic(wake_at) => slept.map_err(|_| Stopped)?,
                () = self.settled.closed() => return Err(Stopped),
                changed = self.rules.changed() => {
                    changed.map_err(|_| Stopped)?;
                    // What waits may be excluded by now; the rescan finds the rest again.
                    self.settler = Settler::new(self.setup.settle);
                    rescan = true;
                }
                changed = self.resumed.changed() => {
                    changed.map_err(|_| Stopped)?;
                    // The interval may have run out during the same sleep and brought its own rescan.
                    rescan = self.resumed.borrow_and_update().is_some_and(|at| at > scanned_at);
                }
                () = self.mailbox.filled() => {}
            }

            let waiting = self.mailbox.take();
            if let Some(fault) = waiting.fault {
                self.on_fault(fault).await;
                rescan = true;
            }
            if self.clock.monotonic() >= next_rescan {
                rescan = true;
                self.failures = 0;
                if self.watch.is_none() {
                    self.start_watcher().await;
                }
            }
            if rescan || waiting.rescan {
                scanned_at = self.rescan().await;
            } else {
                self.on_hints(waiting.paths.into_iter().collect()).await;
            }
            self.scan_new_folders().await;
            self.release_settled().await?;
        }
    }

    async fn start_watcher(&mut self) {
        self.watch = None;
        let (fs, root) = (Arc::clone(&self.fs), self.setup.root.clone());
        let (start, mailbox) = (self.start_watch, self.mailbox.clone());
        let started = tokio::task::spawn_blocking(move || {
            match fs.open_root(&root).and_then(|dir| fs.is_network(&dir)) {
                Ok(true) => return Err(Degraded::NetworkShare),
                Ok(false) => {}
                // The watcher meets the same problem next and reports it.
                Err(error) => {
                    tracing::debug!(%error, "cannot tell whether the root is on a network")
                }
            }
            start(&root, mailbox).map_err(|fault| match fault {
                WatchFault::Limit => Degraded::WatchLimit,
                WatchFault::Failed => Degraded::WatcherFailed,
            })
        })
        .await;
        match joined(started) {
            Some(Ok(watch)) => {
                self.watch = Some(watch);
                self.degrade(None);
            }
            Some(Err(reason)) => self.degrade(Some(reason)),
            None => self.degrade(Some(Degraded::WatcherFailed)),
        }
    }

    async fn on_fault(&mut self, fault: WatchFault) {
        self.failures += 1;
        match fault {
            WatchFault::Limit => {
                self.watch = None;
                self.degrade(Some(Degraded::WatchLimit));
            }
            WatchFault::Failed if self.failures > 1 => {
                self.watch = None;
                self.degrade(Some(Degraded::WatcherFailed));
            }
            WatchFault::Failed => self.start_watcher().await,
        }
    }

    fn degrade(&self, reason: Option<Degraded>) {
        let pair_id = self.setup.pair_id;
        self.status.send_if_modified(|status| {
            if status.degraded == reason {
                return false;
            }
            status.degraded = reason;
            match reason {
                Some(Degraded::WatchLimit) => tracing::warn!(
                    pair_id,
                    "fs.inotify.max_user_watches is used up; this pair finds changes by rescans only"
                ),
                Some(reason) => tracing::warn!(
                    pair_id,
                    ?reason,
                    "no file watcher; this pair finds changes by rescans only"
                ),
                None => tracing::info!(pair_id, "file watcher is running again"),
            }
            true
        });
    }

    /// Returns when the scan began: whatever happens later is not covered by it.
    async fn rescan(&mut self) -> MonotonicInstant {
        let began = self.clock.monotonic();
        let pair_id = self.setup.pair_id;
        let path = self.setup.root.clone();
        let scanned = self
            .blocking(move |fs, index, rules| {
                let root = fs.open_root(&path)?;
                let entries = index.entries(pair_id)?;
                let report = scanner::scan(fs, &root, rules, "", entries)?;
                Ok((Arc::new(root), report))
            })
            .await;
        let mut report = match scanned {
            Some((root, report)) => {
                self.root = Some(root);
                report
            }
            // Nothing is known about the files then, least of all that they are gone.
            None => ScanReport::default(),
        };
        let evicted = report
            .skipped
            .values()
            .filter(|reason| **reason == SkipReason::Placeholder)
            .count();
        if evicted != self.evicted {
            self.evicted = evicted;
            tracing::warn!(
                pair_id,
                evicted,
                "files that are only in a cloud are skipped"
            );
        }
        self.status.send_modify(|status| {
            status.rescans += 1;
            status.skipped = Arc::new(std::mem::take(&mut report.skipped));
            status.rejected = Arc::new(std::mem::take(&mut report.rejected));
            status.unrepresentable = report.unrepresentable;
        });
        // New folders are part of the scan.
        self.new_folders.clear();
        self.hint_all(report);
        began
    }

    fn hint_all(&mut self, report: ScanReport) {
        let now = self.clock.monotonic();
        for (path, seen) in report.changed {
            self.settler.hint(path, seen, now);
        }
    }

    async fn on_hints(&mut self, paths: Vec<String>) {
        let (paths, rejected) = rejected::split_off(paths);
        self.list_rejected(rejected).await;
        if paths.is_empty() {
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let (pair_id, settle) = (self.setup.pair_id, self.setup.settle);
        let looked = self
            .blocking(move |fs, index, rules| {
                let mut out = Vec::new();
                for path in paths {
                    let (seen, id) = look(fs, &root, &path);
                    let known = index.get_entry(pair_id, &path)?;
                    let was_folder = known.as_ref().is_some_and(is_folder);
                    let is_dir = seen == Observed::Dir || (seen == Observed::Gone && was_folder);
                    if rules.excludes(&path, is_dir) {
                        continue;
                    }
                    let is_new = known.is_none_or(|e| Some(e.file_id) != id || e.rel_path != path);
                    // Its files send hints of their own, and on Windows a mere scan touches a folder.
                    if seen == Observed::Dir && !is_new {
                        continue;
                    }
                    let mut scan_after = None;
                    if seen == Observed::Dir {
                        let is_renamed = match id {
                            Some(id) => !index.find_by_file_id(pair_id, id)?.is_empty(),
                            None => false,
                        };
                        // By then the pair worker has moved its entries, and only what is new in it is found.
                        scan_after = Some(if is_renamed { settle * 2 } else { settle });
                    }
                    out.push((path, seen, scan_after));
                }
                Ok(out)
            })
            .await;
        let now = self.clock.monotonic();
        for (path, seen, scan_after) in looked.into_iter().flatten() {
            self.list_skipped(&path, seen);
            if let Some(due) = scan_after.and_then(|after| now.checked_add(after)) {
                self.new_folders.entry(path.clone()).or_insert(due);
            }
            self.settler.hint(path, seen, now);
        }
    }

    /// The file layer does not touch such names, so a listing of the folder tells whether they are there.
    async fn list_rejected(&mut self, paths: BTreeSet<String>) {
        let Some(root) = self.root.clone().filter(|_| !paths.is_empty()) else {
            return;
        };
        let looked = self
            .blocking(move |fs, _, rules| Ok(rejected::are_there(fs, &root, rules, paths)))
            .await;
        self.status.send_if_modified(|status| {
            rejected::update(&mut status.rejected, looked.unwrap_or_default())
        });
    }

    fn list_skipped(&self, path: &str, seen: Observed) {
        self.status.send_if_modified(|status| {
            let known = status.skipped.get(path).copied();
            match seen {
                Observed::Skipped(reason) if known != Some(reason) => {
                    Arc::make_mut(&mut status.skipped).insert(path.to_owned(), reason);
                }
                Observed::File { .. } | Observed::Dir | Observed::Gone if known.is_some() => {
                    Arc::make_mut(&mut status.skipped).remove(path);
                }
                _ => return false,
            }
            true
        });
    }

    async fn scan_new_folders(&mut self) {
        let now = self.clock.monotonic();
        let due: Vec<String> = self
            .new_folders
            .iter()
            .filter(|(_, due)| **due <= now)
            .map(|(path, _)| path.clone())
            .collect();
        self.new_folders.retain(|_, due| *due > now);
        let Some(root) = self.root.clone().filter(|_| !due.is_empty()) else {
            return;
        };
        let pair_id = self.setup.pair_id;
        let reports = self
            .blocking(move |fs, index, rules| {
                let mut reports = Vec::new();
                for folder in due {
                    let entries = index.entries_under(pair_id, &folder)?;
                    match scanner::scan(fs, &root, rules, &folder, entries) {
                        Ok(report) => reports.push(report),
                        Err(error) => tracing::debug!(%error, "a new folder is gone again"),
                    }
                }
                Ok(reports)
            })
            .await;
        for report in reports.into_iter().flatten() {
            for (path, reason) in &report.skipped {
                self.list_skipped(path, Observed::Skipped(*reason));
            }
            if !report.rejected.is_empty() {
                self.status.send_modify(|status| {
                    Arc::make_mut(&mut status.rejected).extend(report.rejected.iter().cloned());
                });
            }
            self.hint_all(report);
        }
    }

    async fn release_settled(&mut self) -> Result<(), Stopped> {
        let due = self.settler.due(self.clock.monotonic());
        let Some(root) = self.root.clone().filter(|_| !due.is_empty()) else {
            return Ok(());
        };
        let looked = self
            .blocking(move |fs, _, _| {
                Ok(due
                    .into_iter()
                    .map(|path| {
                        let (seen, _) = look(fs, &root, &path);
                        (path, seen)
                    })
                    .collect::<Vec<_>>())
            })
            .await;
        let now = self.clock.monotonic();
        for (path, seen) in looked.into_iter().flatten() {
            if self.settler.confirm(&path, seen, now) {
                self.settled.send(path).await.map_err(|_| Stopped)?;
            }
        }
        Ok(())
    }

    /// Runs disk and index work off the async threads. A failure is logged and gives `None`: the next rescan
    /// tries again. Takes `&mut self` because a watcher may not be shared between threads.
    async fn blocking<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&F, &LocalIndexStore, &Rules) -> Result<T, ScanError> + Send + 'static,
    ) -> Option<T> {
        let (fs, index) = (Arc::clone(&self.fs), Arc::clone(&self.index));
        let rules = Arc::clone(&self.rules.borrow());
        let done = tokio::task::spawn_blocking(move || work(&fs, &index, &rules)).await;
        match joined(done)? {
            Ok(value) => Some(value),
            Err(error) => {
                let pair_id = self.setup.pair_id;
                tracing::warn!(pair_id, %error, "cannot look for local changes; trying again at the next rescan");
                None
            }
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum ScanError {
    #[error(transparent)]
    Fs(#[from] FsError),
    #[error(transparent)]
    Index(#[from] IndexError),
}

fn joined<T>(result: Result<T, JoinError>) -> Option<T> {
    result
        .inspect_err(|error| tracing::error!(%error, "a local-change worker did not finish"))
        .ok()
}

fn look<F: PlatformFs>(
    fs: &F,
    root: &F::Dir,
    path: &str,
) -> (Observed, Option<crate::platform_fs::FileId>) {
    match fs.stat_no_follow(root, path) {
        Ok(stat) => (observed(&stat), Some(stat.id)),
        // Below a link there is nothing of this pair.
        Err(error) if error.is_not_found() || matches!(error, FsError::EscapesRoot) => {
            (Observed::Gone, None)
        }
        Err(error) => {
            tracing::debug!(%error, "a changed path cannot be inspected");
            (Observed::Unreadable, None)
        }
    }
}
