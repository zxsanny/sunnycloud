//! The change feed of the fake server as the feed loop reads it: cursors, pages and long polls.

use std::collections::BTreeMap;
use std::time::Duration;

use sync_core::SyncError;
use sync_core_proto::{ChangeItem, ChangePage, Cursor, ResyncReason};
use tokio::time::{Instant, sleep};
use uuid::Uuid;

use super::feed::SeenNodes;
use super::server::FakeServer;
use crate::feed_loop::FeedServer;

const PAGE: usize = 3;
const MOMENT: Duration = Duration::from_millis(2);

#[derive(Default)]
pub struct Feed {
    pub(super) epoch: u64,
    /// The nodes as they were at the last poll, and the latest row of each.
    stamped: SeenNodes,
    rows: BTreeMap<Uuid, ChangeItem>,
    /// Deletes up to here are forgotten.
    purged: u64,
    refuse: Option<SyncError>,
    pages_left: Option<u32>,
    at_once: u32,
    pub polls: Polls,
    gate: Gate,
}

/// Whether a download that has begun may go on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gate {
    #[default]
    Open,
    HoldsNext,
    Holds,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Polls {
    pub answered: u32,
    pub most_at_once: u32,
}

impl FakeServer {
    pub fn polls(&self) -> Polls {
        self.state().feed.polls
    }

    /// `HoldsNext`: the next download waits until the gate is open again.
    pub fn set_gate(&self, gate: Gate) {
        self.state().feed.gate = gate;
    }

    pub fn holds_a_download(&self) -> bool {
        self.state().feed.gate == Gate::Holds
    }

    pub(super) async fn held(&self) {
        {
            let gate = &mut self.state().feed.gate;
            if *gate != Gate::HoldsNext {
                return;
            }
            *gate = Gate::Holds;
        }
        while self.holds_a_download() {
            sleep(MOMENT).await;
        }
    }

    /// Every poll fails like this.
    pub fn refuse_polls(&self, error: Option<SyncError>) {
        self.state().feed.refuse = error;
    }

    /// The connection breaks after so many pages of the feed.
    pub fn break_feed_after(&self, pages: Option<u32>) {
        self.state().feed.pages_left = pages;
    }

    /// The server forgets the deletes until now.
    pub fn purge(&self) {
        self.stamp();
        let mut state = self.state();
        state.seq += 1;
        state.feed.purged = state.seq;
    }

    pub fn head(&self) -> Cursor {
        self.stamp();
        let state = self.state();
        Cursor::new(state.feed.epoch, state.seq)
    }

    /// Gives what changed since the last time a new number.
    fn stamp(&self) {
        let mut seen = std::mem::take(&mut self.state().feed.stamped);
        let items = self.changes(&mut seen);
        let mut state = self.state();
        let feed = &mut state.feed;
        feed.rows.extend(items.into_iter().map(|i| (i.node_id, i)));
        // The row of a deleted folder stands for what was in it.
        feed.rows.retain(|id, row| {
            seen.contains_key(id) || row.state == sync_core_proto::ChangeState::Tombstone
        });
        feed.stamped = seen;
    }

    fn page(&self, cursor: Cursor) -> Result<ChangePage, SyncError> {
        self.stamp();
        let mut state = self.call()?;
        let seq = state.seq;
        let feed = &mut state.feed;
        if let Some(error) = feed.refuse.clone() {
            return Err(error);
        }
        let reason = if cursor.epoch != feed.epoch {
            Some(ResyncReason::EpochChanged)
        } else if cursor.seq < feed.purged {
            Some(ResyncReason::BelowPurgeHorizon)
        } else {
            (cursor.seq > seq).then_some(ResyncReason::CursorAhead)
        };
        if let Some(reason) = reason {
            return Err(SyncError::ResyncRequired { reason });
        }
        let mut items: Vec<_> = feed.rows.values().cloned().collect();
        items.retain(|item| item.seq > cursor.seq);
        items.sort_by_key(|item| item.seq);
        let has_more = items.len() > PAGE;
        items.truncate(PAGE);
        let last = items.last().map_or(cursor.seq, |item| item.seq);
        if !items.is_empty() {
            match &mut feed.pages_left {
                Some(0) => return Err(SyncError::Transport(sc_error::TransportKind::Connect)),
                Some(left) => *left -= 1,
                None => {}
            }
        }
        Ok(ChangePage {
            items,
            next_cursor: Cursor::new(feed.epoch, last),
            has_more,
        })
    }
}

/// Counts a poll until it is answered or dropped.
struct InFlight<'a>(&'a FakeServer);

impl<'a> InFlight<'a> {
    fn new(server: &'a FakeServer) -> Self {
        let mut state = server.state();
        let feed = &mut state.feed;
        feed.at_once += 1;
        feed.polls.most_at_once = feed.polls.most_at_once.max(feed.at_once);
        Self(server)
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.state().feed.at_once -= 1;
    }
}

impl FeedServer for FakeServer {
    async fn poll_changes(&self, cursor: Cursor, wait: Duration) -> Result<ChangePage, SyncError> {
        let _in_flight = InFlight::new(self);
        let until = Instant::now() + wait;
        loop {
            let page = self.page(cursor);
            let is_empty = page.as_ref().is_ok_and(|page| page.items.is_empty());
            if is_empty && Instant::now() < until {
                sleep(MOMENT).await;
                continue;
            }
            if page.is_err() {
                // The rest of sync-core after a failure.
                sleep(MOMENT).await;
            }
            self.state().feed.polls.answered += 1;
            return page;
        }
    }

    async fn head_cursor(&self) -> Result<Cursor, SyncError> {
        drop(self.call()?);
        Ok(self.head())
    }
}
