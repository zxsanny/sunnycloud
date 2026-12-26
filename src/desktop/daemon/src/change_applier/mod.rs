//! Applies the server's changes to the local files of one pair (14 §5 step 7).
//!
//! The rows come from the local index, where the feed loop puts them ([`LocalIndexStore::take_rows`]). A row is
//! applied only to a file that is still what the index says; a file with a change of its own waits with its row
//! until that change is sent. Folders, moves and names come first ([`place`]), then the deletes of the whole run
//! pass the delete guard together ([`deletes`]), then content is downloaded to a temp file, verified and put in
//! place ([`downloads`]). What a stop leaves half done is put right by [`ChangeApplier::recover`].

mod deletes;
mod downloads;
mod holds;
mod listing;
mod names;
mod pass;
mod place;
mod start;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use tokio::runtime::Handle;

use crate::delete_guard::{DeleteGuard, HeldDeletes};
use crate::local_index::LocalIndexStore;
use crate::locked::locked;
use crate::pair_worker::{PairLink, PairServer, Run, Stop};
use crate::platform_fs::PlatformFs;
pub(crate) use listing::{LISTINGS_AT_ONCE, gone_row, list_folder, live_row};
pub(crate) use names::escaped_from;
use pass::Pass;
pub(crate) use pass::{join, matches};
pub(crate) use start::settle_writes;

/// What the applier and the first-sync merger of one pair work with.
pub struct ApplierSetup<F, S> {
    pub fs: Arc<F>,
    pub server: Arc<S>,
    pub index: Arc<LocalIndexStore>,
    pub guard: Arc<DeleteGuard>,
    /// The one the pair worker has.
    pub link: Arc<PairLink>,
    pub pair_id: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Applied {
    /// Rows that stay in the index until a local change is sent, a name is free or a file can be read.
    pub waiting: usize,
    /// A waiting row may be older than something this device sent since the feed was read; reading it again
    /// settles that.
    pub poll_again: bool,
}

/// Remote deletes the user confirmed, by their paths.
pub type Confirmed = Mutex<BTreeSet<String>>;

pub struct ChangeApplier<F, S> {
    setup: Arc<ApplierSetup<F, S>>,
}

impl<F: PlatformFs + 'static, S: PairServer> ChangeApplier<F, S> {
    pub fn new(setup: Arc<ApplierSetup<F, S>>) -> Self {
        Self { setup }
    }

    /// Puts right what a stop left half done. False while the pair has no root: the watcher, the worker and
    /// [`Self::apply`] of this pair may start only after it returned true, or a download that never got its name
    /// looks like a file the user deleted.
    pub async fn recover(&self) -> Result<bool, Stop> {
        self.blocking(|setup| start::recover(&setup)).await
    }

    /// Applies the kept rows of the pair. The feed may be read on meanwhile; what it brings is for the next run.
    /// `confirmed` are the remote deletes of a hold resolved with `ConfirmDeletes`; what is done is taken out of it.
    /// `Err` when nothing more can be done now; what is left is tried again by the next call.
    pub async fn apply(&self, run: Run, confirmed: Arc<Confirmed>) -> Result<Applied, Stop> {
        let runtime = Handle::current();
        self.blocking(move |setup| {
            // Ends with the work, also when nobody waits for it any more.
            let _run = run;
            match Pass::open(setup)? {
                Some(pass) => {
                    // Read after the pair was seen active: they are passed on before a hold ends.
                    let known = locked(&confirmed).clone();
                    let applied = runtime.block_on(pass.run(&known))?;
                    locked(&confirmed).retain(|path| !known.contains(path));
                    Ok(applied)
                }
                None => Ok(Applied::default()),
            }
        })
        .await
    }

    /// Undoes the deletes of a hold resolved with `RestoreFromServer`. The next [`Self::apply`] downloads what was
    /// deleted here; what was deleted on the server stays here and is new to the next rescan, so it is uploaded.
    pub async fn restore(&self, held: HeldDeletes) -> Result<(), Stop> {
        self.blocking(move |setup| holds::restore(&setup, &held))
            .await
    }

    /// Runs on a blocking thread, so disk and index calls are made in place. A panic ends only this call.
    async fn blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce(Arc<ApplierSetup<F, S>>) -> Result<T, Stop> + Send + 'static,
    ) -> Result<T, Stop> {
        let setup = Arc::clone(&self.setup);
        tokio::task::spawn_blocking(move || work(setup)).await?
    }
}
