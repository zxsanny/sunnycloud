//! The status, and telling its subscribers about every change of it.

use std::sync::{Arc, Mutex, Weak};

use ipc_schema::{
    AccountView, ControlResult, DaemonStatus, LoginState, NodeId, PairId, PairState, PairView,
    StatusEvent, StatusSink,
};
use tokio::sync::Mutex as AsyncMutex;

use super::answer::{blocking, internal};
use super::{Connect, Control, lists};
use crate::delete_guard::hold_view;
use crate::local_index::{self, Pair};
use crate::locked::locked;
use crate::platform_fs::PlatformFs;

#[derive(Default)]
pub(super) struct Subscribers {
    sinks: Mutex<Vec<Weak<dyn StatusSink>>>,
    /// The status they know. Locked from before a status is made until it is sent, so a newer one is never
    /// followed by an older one.
    known: AsyncMutex<Option<DaemonStatus>>,
}

impl Subscribers {
    fn live(&self) -> Vec<Arc<dyn StatusSink>> {
        let mut sinks = locked(&self.sinks);
        sinks.retain(|sink| sink.strong_count() > 0);
        sinks.iter().filter_map(Weak::upgrade).collect()
    }

    fn add(&self, sink: &Arc<dyn StatusSink>) {
        let mut sinks = locked(&self.sinks);
        sinks.push(Arc::downgrade(sink));
    }

    /// Sends `status` unless it is the one they know.
    fn tell(&self, known: &mut Option<DaemonStatus>, status: DaemonStatus) {
        if known.as_ref() == Some(&status) {
            return;
        }
        for sink in self.live() {
            sink.send(StatusEvent {
                status: status.clone(),
            });
        }
        *known = Some(status);
    }
}

impl<F: PlatformFs + 'static, C: Connect> Control<F, C> {
    pub(super) async fn add_subscriber(&self, sink: &Arc<dyn StatusSink>) -> ControlResult<()> {
        let mut known = self.subscribers.known.lock().await;
        let status = self.make_status().await?;
        self.subscribers.tell(&mut known, status);
        self.subscribers.add(sink);
        Ok(())
    }

    /// Every method that changes something calls it before it answers.
    pub(super) async fn publish(&self) {
        let mut known = self.subscribers.known.lock().await;
        if self.subscribers.live().is_empty() {
            return;
        }
        match self.make_status().await {
            Ok(status) => self.subscribers.tell(&mut known, status),
            Err(error) => tracing::error!(%error, "the subscribers do not get the new status"),
        }
    }

    pub(super) async fn make_status(&self) -> ControlResult<DaemonStatus> {
        let server_url = self.connection.url();
        let signed_in = self.setup.session.login_status() == LoginState::Approved;
        let update_available = self.setup.update.borrow().clone();
        let fronts = self.setup.pairs.fronts();
        let refused = self.setup.pairs.refused();
        let index = Arc::clone(&self.setup.index);
        blocking(move || {
            let mut status = DaemonStatus {
                server_url,
                account: None,
                pairs: Vec::new(),
                skipped_count: 0,
                escaped_count: 0,
                problem_count: 0,
                holds: Vec::new(),
                update_available,
                access_denied: refused.into_iter().map(PairId).collect(),
                watcher_degraded: Vec::new(),
            };
            if signed_in {
                let account_id = index.account().map_err(|error| internal(&error))?;
                status.account = Some(AccountView {
                    account_id: account_id.unwrap_or_default(),
                });
            }
            for pair in index.pairs().map_err(|error| internal(&error))? {
                let none = crate::local_changes::FrontStatus::default();
                let front = fronts.get(&pair.id).unwrap_or(&none);
                let counts =
                    lists::counts(&index, pair.id, front).map_err(|error| internal(&error))?;
                status.skipped_count += counts.skipped;
                status.escaped_count += counts.escaped;
                status.problem_count += counts.problems;
                if front.degraded.is_some() {
                    status.watcher_degraded.push(PairId(pair.id));
                }
                // A hold that cannot be read is in the log; the pair is shown as held all the same.
                status.holds.extend(hold_view(&pair).ok().flatten());
                status.pairs.push(view(pair)?);
            }
            Ok(status)
        })
        .await
    }
}

pub(super) fn view(pair: Pair) -> ControlResult<PairView> {
    let server_node_id = NodeId::parse(&pair.server_node_id.to_string());
    Ok(PairView {
        pair_id: PairId(pair.id),
        local_root: pair.local_root,
        server_node_id: server_node_id.map_err(|error| internal(&error))?,
        state: match pair.state {
            local_index::PairState::Active => PairState::Active,
            local_index::PairState::Paused => PairState::Paused,
            local_index::PairState::HoldMassDelete => PairState::HoldMassDelete,
            local_index::PairState::RootMissing => PairState::RootMissing,
        },
        rules_text: pair.rules,
    })
}
