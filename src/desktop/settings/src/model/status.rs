//! The three lists of the Status tab. They are read when the tab is open, and again when the daemon counts another
//! number of entries.

use ipc_schema::{
    DaemonStatus, EscapedEntry, EscapedPage, PageToken, PairState, ProblemEntry, ProblemPage,
    ProblemReason, SkipReason, SkippedEntry, SkippedPage,
};

use super::list::Paged;
use super::{Answer, Effect, Ticket};
use crate::text::counted;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Skipped,
    Escaped,
    Problems,
}

#[derive(Debug)]
pub enum Msg {
    Opened,
    Closed,
    More(Kind),
    Skipped(Ticket, Answer<SkippedPage>),
    Escaped(Ticket, Answer<EscapedPage>),
    Problems(Ticket, Answer<ProblemPage>),
}

#[derive(Debug, Default)]
pub struct Lists {
    open: bool,
    /// How many entries the daemon counted when the lists were last asked for.
    counted: [Option<u64>; 3],
    pub skipped: Paged<SkippedEntry>,
    pub escaped: Paged<EscapedEntry>,
    pub problems: Paged<ProblemEntry>,
}

type Question = Option<(Ticket, Option<PageToken>)>;

impl Lists {
    pub fn update(&mut self, msg: Msg, status: Option<&DaemonStatus>) -> Vec<Effect> {
        let effect = match msg {
            Msg::Opened => {
                self.open = true;
                self.counted = [None; 3];
                return status.map(|status| self.read(status)).unwrap_or_default();
            }
            Msg::Closed => {
                self.open = false;
                None
            }
            Msg::More(Kind::Skipped) => skipped(self.skipped.more()),
            Msg::More(Kind::Escaped) => escaped(self.escaped.more()),
            Msg::More(Kind::Problems) => problems(self.problems.more()),
            Msg::Skipped(ticket, page) => {
                let page = page.map(|page| (page.items, page.next));
                skipped(self.skipped.answer(ticket, page))
            }
            Msg::Escaped(ticket, page) => {
                let page = page.map(|page| (page.items, page.next));
                escaped(self.escaped.answer(ticket, page))
            }
            Msg::Problems(ticket, page) => {
                let page = page.map(|page| (page.items, page.next));
                problems(self.problems.answer(ticket, page))
            }
        };
        effect.into_iter().collect()
    }

    pub(super) fn status(&mut self, status: &DaemonStatus) -> Vec<Effect> {
        if self.open {
            self.read(status)
        } else {
            Vec::new()
        }
    }

    fn read(&mut self, status: &DaemonStatus) -> Vec<Effect> {
        let now = [
            status.skipped_count,
            status.escaped_count,
            status.problem_count,
        ]
        .map(Some);
        let before = std::mem::replace(&mut self.counted, now);
        let changed = |list: usize| now[list] != before[list];
        let mut effects = Vec::new();
        if changed(0) {
            effects.extend(skipped(Some(self.skipped.reload())));
        }
        if changed(1) {
            effects.extend(escaped(Some(self.escaped.reload())));
        }
        if changed(2) {
            effects.extend(problems(Some(self.problems.reload())));
        }
        effects
    }
}

fn skipped(question: Question) -> Option<Effect> {
    question.map(|(ticket, page)| Effect::ListSkipped(ticket, page))
}

fn escaped(question: Question) -> Option<Effect> {
    question.map(|(ticket, page)| Effect::ListEscaped(ticket, page))
}

fn problems(question: Question) -> Option<Effect> {
    question.map(|(ticket, page)| Effect::ListProblems(ticket, page))
}

/// The line at the top of the tab, and the sentence under it.
pub fn headline(status: &DaemonStatus, signed_in: bool) -> (&'static str, String) {
    if !signed_in {
        let text = "Sign in in the Account tab to sync your folders.";
        return ("Not signed in", text.to_owned());
    }
    if status.pairs.is_empty() {
        let text = "Add a folder pair in the Folders tab.";
        return ("Nothing to sync yet", text.to_owned());
    }
    let count = |wanted: &[PairState]| {
        let pairs = status.pairs.iter();
        pairs.filter(|pair| wanted.contains(&pair.state)).count()
    };
    let active = count(&[PairState::Active]);
    let paused = count(&[PairState::Paused]);
    let held = count(&[PairState::HoldMassDelete, PairState::RootMissing]);
    let title = match (active, held) {
        (0, 0) => "Paused",
        (0, _) => "Waiting for you",
        _ => "Sync is on",
    };
    let mut parts = vec![format!(
        "{} active",
        counted(active as u64, "pair", "pairs")
    )];
    if paused > 0 {
        parts.push(format!("{paused} paused"));
    }
    if held > 0 {
        parts.push(format!("{held} waiting for you"));
    }
    (title, format!("{}.", parts.join(", ")))
}

pub fn skip_reason(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::Placeholder => "Online-only placeholder",
        SkipReason::Symlink => "Symbolic link",
        SkipReason::Junction => "Junction (link)",
        SkipReason::SpecialFile => "Not a regular file",
    }
}

/// What is wrong with the file, and what the user can do.
pub fn problem_reason(reason: ProblemReason) -> &'static str {
    match reason {
        ProblemReason::InvalidName => "The server doesn't accept this name. Rename the file.",
        ProblemReason::NameConflict => {
            "The server already has this name in other upper and lower case. Rename one of the two."
        }
        ProblemReason::QuotaExceeded => "Your storage on the server is full. Free some space.",
        ProblemReason::SizeTooLarge => "This file is too large for the server.",
        ProblemReason::SessionCapReached => {
            "Too many uploads at once. sunnycloud tries again by itself."
        }
        ProblemReason::ParentGone => {
            "Its folder is gone on the server. Move the file to another folder."
        }
        ProblemReason::TrashUnavailable => {
            "Deleted on the server, but this disk has no trash. Delete the file here yourself."
        }
        ProblemReason::Other => "This file could not be synced.",
    }
}
