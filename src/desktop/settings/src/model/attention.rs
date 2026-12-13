//! Attention tab: what sync holds back until the user decides. Deletes are sent only after a second question, and
//! only for the numbers that question named.

use std::collections::HashSet;

use ipc_schema::{DaemonStatus, HoldDecision, HoldKind, HoldView, PairId};

use super::{Answer, Effect};
use crate::text::{Shown, counted};

#[derive(Debug)]
pub enum Msg {
    Restore(PairId),
    /// "Delete on server too": asks first.
    Delete(PairId),
    Confirm,
    Decline,
    Decided(PairId, Answer<()>),
}

#[derive(Debug, Default)]
pub struct Attention {
    holds: Vec<HoldView>,
    /// The hold the second question is about, as it was when the question was asked.
    pub asking: Option<HoldView>,
    pub busy: HashSet<PairId>,
    pub error: Option<Shown>,
}

impl Attention {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::Restore(pair) => {
                self.asking = None;
                self.decide(pair, HoldDecision::RestoreFromServer)
            }
            Msg::Delete(pair) => {
                self.error = None;
                self.asking = self.mass_delete(pair).cloned();
                Vec::new()
            }
            Msg::Confirm => match self.asking.take() {
                Some(hold) => self.decide(hold.pair_id, HoldDecision::ConfirmDeletes),
                None => Vec::new(),
            },
            Msg::Decline => {
                self.asking = None;
                Vec::new()
            }
            Msg::Decided(pair, answer) => {
                self.busy.remove(&pair);
                self.error = answer.err().as_ref().map(Shown::from);
                vec![Effect::Status]
            }
        }
    }

    pub(super) fn status(&mut self, status: &DaemonStatus) {
        self.holds.clone_from(&status.holds);
        // With other numbers it is another question.
        self.asking = self
            .asking
            .take()
            .filter(|asked| self.holds.contains(asked));
    }

    fn mass_delete(&self, pair: PairId) -> Option<&HoldView> {
        self.holds
            .iter()
            .find(|hold| hold.pair_id == pair && hold.kind == HoldKind::MassDelete)
    }

    fn decide(&mut self, pair: PairId, decision: HoldDecision) -> Vec<Effect> {
        if self.mass_delete(pair).is_none() || !self.busy.insert(pair) {
            return Vec::new();
        }
        self.error = None;
        vec![Effect::ResolveHold(pair, decision)]
    }
}

/// What the window says about a folder the system refuses the daemon (AC-67, macOS).
pub const ACCESS_DENIED: &str = "access denied: allow access in System Settings";

/// The holds to show. A refused pair is also held as root missing (14 §5), which would say the wrong thing about it.
pub fn holds(status: &DaemonStatus) -> impl Iterator<Item = &HoldView> {
    status.holds.iter().filter(|hold| {
        hold.kind != HoldKind::RootMissing || !status.access_denied.contains(&hold.pair_id)
    })
}

/// What a mass delete hold says. Which side the files were deleted on changes what the two buttons do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoldText {
    pub explanation: String,
    pub restore: &'static str,
    pub delete: &'static str,
    pub question: String,
}

pub fn hold_text(hold: &HoldView) -> HoldText {
    let files = |number: u32| counted(u64::from(number), "file", "files");
    let (here, there) = (hold.local_deletes, hold.remote_deletes);
    match (here, there) {
        (_, 0) => HoldText {
            explanation: format!(
                "{} deleted in this folder at once. sunnycloud keeps them on the server until you decide.",
                were(here)
            ),
            restore: "Restore from server",
            delete: "Delete on server too",
            question: format!("Delete {} on the server too?", files(here)),
        },
        (0, _) => HoldText {
            explanation: format!(
                "{} deleted on the server at once. sunnycloud keeps them on this computer until you decide.",
                were(there)
            ),
            restore: "Keep and upload again",
            delete: "Delete here too",
            question: format!("Delete {} on this computer too?", files(there)),
        },
        _ => HoldText {
            explanation: format!(
                "{} deleted in this folder and {} on the server. sunnycloud keeps the other copies until you decide.",
                were(here),
                files(there)
            ),
            restore: "Undo the deletions",
            delete: "Delete on both sides",
            question: format!(
                "Delete {} on the server and {} on this computer too?",
                files(here),
                files(there)
            ),
        },
    }
}

fn were(number: u32) -> String {
    counted(u64::from(number), "file was", "files were")
}
