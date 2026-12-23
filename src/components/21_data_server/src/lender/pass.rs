//! The loop of the lending computer. One pass asks the main server what to do and does it: erase, bring back, prove, fetch. A
//! pass that did something is followed by the next at once, else after [`LenderSettings::pause`].

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use contracts::{
    ByteRange, CopyAnswer, LentFile, LentSpace, LentWork, MAX_LENT_RANGE, MAX_LENT_REPORT,
    RepairOutcome,
};
use futures_util::StreamExt;
use sc_observability::{log_info, log_warn};
use tokio::time::Instant;
use uuid::Uuid;

use super::link::LenderLink;
use super::offer::{AskedBack, PIECE};
use super::store::{LentStore, StoreError};
use crate::copy::LinkError;
use crate::copy::send::send;

/// Bytes collected before they are written to the part.
const WRITE_PIECE: usize = 1 << 20;

#[derive(Debug, Clone, Copy)]
pub struct LenderSettings {
    /// The most the copies may take.
    pub limit: u64,
    /// What stays free on the disk for its owner.
    pub free_floor: u64,
    /// The wait after a pass with nothing to do, or one that failed.
    pub pause: Duration,
    /// How fast the program re-reads its own copies, in bytes a second.
    pub check_rate: u64,
}

impl Default for LenderSettings {
    fn default() -> Self {
        LenderSettings {
            limit: 0,
            free_floor: 0,
            pause: Duration::from_secs(60),
            check_rate: 1 << 20,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LenderError {
    #[error("the main server's answer")]
    Link(#[from] LinkError),
    #[error("the lent folder")]
    Store(#[from] StoreError),
    #[error("a step was cut")]
    Cut(#[from] tokio::task::JoinError),
}

impl From<std::io::Error> for LenderError {
    fn from(error: std::io::Error) -> Self {
        LenderError::Store(error.into())
    }
}

/// Why the loop ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    Stopped,
    /// The computer was removed on the main server, and everything here is erased.
    Removed,
}

enum Pass {
    Idle,
    Worked,
    Removed,
}

pub struct Lender {
    link: Arc<dyn LenderLink>,
    store: Arc<LentStore>,
    settings: LenderSettings,
}

/// Where the program's own check of its copies stands.
struct SelfCheck {
    last: Option<Uuid>,
    credit: u64,
    at: Instant,
}

impl Lender {
    pub fn new(
        link: Arc<dyn LenderLink>,
        store: Arc<LentStore>,
        settings: LenderSettings,
    ) -> Lender {
        Lender {
            link,
            store,
            settings,
        }
    }

    /// Runs until `stop` completes or the main server ordered everything erased. A cut anywhere is safe: a part is
    /// continued, a report is sent again.
    pub async fn run(&self, stop: impl Future<Output = ()>) -> Ended {
        tokio::pin!(stop);
        tokio::select! {
            () = &mut stop => Ended::Stopped,
            () = self.until_removed() => Ended::Removed,
        }
    }

    async fn until_removed(&self) {
        let mut reported = false;
        let mut check = SelfCheck {
            last: None,
            credit: 0,
            at: Instant::now(),
        };
        loop {
            let pass = self.step(&mut reported, &mut check).await;
            match pass {
                Ok(Pass::Removed) => return,
                Ok(Pass::Worked) => continue,
                Ok(Pass::Idle) => {}
                Err(LenderError::Link(LinkError::Unreachable)) => {
                    log_warn!("main server not reached", err_code = "main_unreachable");
                }
                Err(LenderError::Link(LinkError::Refused)) => {
                    // Never a reason to erase: a restored server does not know this computer until it joins again.
                    log_warn!(
                        "main server refused this computer; its copies are kept",
                        err_code = "storage_machine_refused"
                    );
                }
                Err(error) => {
                    log_warn!("pass failed", err_code = "lender_pass_failed", err = &error);
                }
            }
            tokio::time::sleep(self.settings.pause).await;
        }
    }

    async fn step(&self, reported: &mut bool, check: &mut SelfCheck) -> Result<Pass, LenderError> {
        if !*reported {
            // Files of an earlier join, or put in place just before the program was stopped.
            let mut refused = false;
            for files in self.store.held().chunks(MAX_LENT_REPORT) {
                match self.link.held(files).await {
                    Ok(()) => {}
                    // A removed computer is refused here and gets its erase order below.
                    Err(LinkError::Refused) => {
                        refused = true;
                        break;
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            *reported = !refused;
        }
        let pass = self.pass().await?;
        if matches!(pass, Pass::Idle) {
            self.self_check(check).await?;
        }
        Ok(pass)
    }

    /// One exchange with the main server; `true` when there was something to do.
    async fn pass(&self) -> Result<Pass, LenderError> {
        let space = self.space().await?;
        match self.link.work(space).await? {
            LentWork::EraseEverything => {
                self.blocking(|store| store.erase_everything()).await?;
                self.link.erased_everything().await?;
                self.blocking(|store| store.forget_token()).await?;
                log_info!("this computer was removed; its copies are erased");
                Ok(Pass::Removed)
            }
            LentWork::Some {
                erase,
                fetch,
                questions,
                offer,
            } => {
                let mut worked = !erase.is_empty() || !questions.is_empty();
                self.erase(erase).await?;
                for file in offer {
                    worked |= self.bring_back(file).await?;
                }
                for question in questions {
                    let (id, key) = (question.blob_id, question.key);
                    match self.blocking(move |store| store.answer(id, &key)).await {
                        Ok(digest) => {
                            let answer = CopyAnswer {
                                question_id: question.id,
                                digest,
                            };
                            self.link.answer(&[answer]).await?;
                        }
                        Err(LenderError::Store(StoreError::Damaged)) => self.lost(id).await?,
                        Err(error) => return Err(error),
                    }
                }
                for file in fetch {
                    worked |= self.fetch(file).await?;
                }
                Ok(if worked { Pass::Worked } else { Pass::Idle })
            }
        }
    }

    async fn space(&self) -> Result<LentSpace, LenderError> {
        let LenderSettings {
            limit, free_floor, ..
        } = self.settings;
        self.blocking(move |store| {
            Ok::<_, StoreError>(LentSpace {
                limit,
                used: store.used()?,
                free: store.free()?.saturating_sub(free_floor),
            })
        })
        .await
    }

    async fn erase(&self, ids: Vec<Uuid>) -> Result<(), LenderError> {
        for ids in ids.chunks(MAX_LENT_REPORT) {
            let erased = ids.to_vec();
            self.blocking(move |store| erased.into_iter().try_for_each(|id| store.erase(id)))
                .await?;
            self.link.erased(ids).await?;
        }
        Ok(())
    }

    /// Offers a copy the main server lost or found damaged. `true` when it was repaired with it; a copy the main server
    /// does not take is no reason to stop, and it asks again if it still needs one.
    async fn bring_back(&self, file: LentFile) -> Result<bool, LenderError> {
        let id = file.blob_id;
        match self.blocking(move |store| store.check(id)).await {
            Ok(()) => {}
            Err(LenderError::Store(StoreError::Damaged)) => {
                self.lost(id).await?;
                return Ok(false);
            }
            Err(error) => return Err(error),
        }
        let copy = AskedBack {
            link: Arc::clone(&self.link),
            store: Arc::clone(&self.store),
            file,
        };
        match send(&copy, file.stored_len, PIECE).await {
            Ok(outcome) => Ok(outcome == Some(RepairOutcome::Repaired)),
            Err(LinkError::NotEligible) => Ok(false),
            Err(error @ (LinkError::Unreachable | LinkError::Refused)) => Err(error.into()),
            Err(error) => {
                log_warn!(
                    "a copy was not taken back",
                    err_code = "lent_copy_not_taken",
                    err = &error
                );
                Ok(false)
            }
        }
    }

    /// The copy is of no use: it goes, and the main server is told, so that it is fetched again.
    async fn lost(&self, id: Uuid) -> Result<(), LenderError> {
        log_warn!(
            "a copy is damaged or missing; it is fetched again",
            err_code = "lent_copy_damaged"
        );
        self.link.lost(&[id]).await?;
        self.blocking(move |store| store.erase(id)).await
    }

    /// Fetches one file from where an earlier attempt stopped. `false` when it was not fetched: no room, or not handed
    /// out any more.
    async fn fetch(&self, file: LentFile) -> Result<bool, LenderError> {
        let id = file.blob_id;
        let mut have = self.blocking(move |store| store.part_len(id)).await?;
        if have > file.stored_len {
            self.blocking(move |store| store.drop_part(id)).await?;
            have = 0;
        }
        // The main server took this file for lost, so an older copy of it only takes room.
        self.blocking(move |store| store.drop_copy(id)).await?;
        let space = self.space().await?;
        let room = space.free.min(space.limit.saturating_sub(space.used));
        if file.stored_len - have > room {
            log_warn!(
                "no room for a file; free space or raise the limit",
                err_code = "lent_space_full"
            );
            return Ok(false);
        }
        while have < file.stored_len {
            let end = file.stored_len.min(have + MAX_LENT_RANGE) - 1;
            match self.fetch_range(id, ByteRange { start: have, end }).await {
                Ok(()) => have = end + 1,
                Err(LenderError::Link(
                    LinkError::NotAvailable | LinkError::RangeNotSatisfiable,
                )) => {
                    self.blocking(move |store| store.drop_part(id)).await?;
                    return Ok(false);
                }
                Err(error) => return Err(error),
            }
        }
        self.blocking(move |store| store.install(id)).await?;
        self.link.held(&[file]).await?;
        Ok(true)
    }

    async fn fetch_range(&self, id: Uuid, range: ByteRange) -> Result<(), LenderError> {
        let mut body = self.link.open(id, range).await?;
        let mut offset = range.start;
        let mut piece = Vec::with_capacity(WRITE_PIECE);
        loop {
            let next = body.next().await;
            let ended = next.is_none();
            if let Some(bytes) = next {
                let bytes = bytes.map_err(|_| LinkError::Unreachable)?;
                piece.extend_from_slice(&bytes);
            }
            if piece.len() >= WRITE_PIECE || (ended && !piece.is_empty()) {
                let bytes = std::mem::take(&mut piece);
                let (at, len) = (offset, bytes.len() as u64);
                self.blocking(move |store| store.write_part(id, at, &bytes))
                    .await?;
                offset += len;
            }
            if ended {
                break;
            }
        }
        if offset != range.end + 1 {
            return Err(LinkError::Unreachable.into());
        }
        self.blocking(move |store| store.sync_part(id)).await
    }

    /// Re-reads copies one after another, no faster than the rate, and starts over at the end.
    async fn self_check(&self, check: &mut SelfCheck) -> Result<(), LenderError> {
        let seconds = check.at.elapsed().as_secs();
        check.at = Instant::now();
        // A long file waits until enough has been earned for it, then it is read in one go.
        let earned = self.settings.check_rate.saturating_mul(seconds.max(1));
        check.credit = check.credit.saturating_add(earned);
        let Some(file) = self.store.next_after(check.last) else {
            check.credit = 0;
            return Ok(());
        };
        if check.credit < file.stored_len {
            return Ok(());
        }
        check.credit = 0;
        check.last = Some(file.blob_id);
        let id = file.blob_id;
        match self.blocking(move |store| store.check(id)).await {
            Ok(()) => Ok(()),
            Err(LenderError::Store(StoreError::Damaged)) => self.lost(id).await,
            Err(error) => Err(error),
        }
    }

    async fn blocking<T: Send + 'static, E: Into<StoreError> + Send + 'static>(
        &self,
        step: impl FnOnce(&LentStore) -> Result<T, E> + Send + 'static,
    ) -> Result<T, LenderError> {
        let store = Arc::clone(&self.store);
        let done = tokio::task::spawn_blocking(move || step(&store).map_err(Into::into)).await?;
        Ok(done?)
    }
}
