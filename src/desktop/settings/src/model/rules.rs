//! Rules tab: the patterns of one pair at a time. The daemon is the only one who checks them; the window only marks
//! the line the daemon names, and follows that line while the text around it changes.

use std::collections::HashMap;

use ipc_schema::{ControlError, DaemonStatus, PairId};

use super::{Answer, Effect};
use crate::daemon_client::ClientError;
use crate::text::Shown;

#[derive(Debug)]
pub enum Msg {
    /// The pair at this place of the daemon's list.
    Select(usize),
    Edited(String),
    Save,
    Saved(PairId, Answer<()>),
}

#[derive(Debug, Default)]
pub struct Rules {
    pairs: Vec<PairId>,
    pub selected: Option<PairId>,
    drafts: HashMap<PairId, Draft>,
    /// Counts the texts the daemon took.
    pub applied: i32,
}

/// The text in the field of one pair.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub text: String,
    /// What the daemon has.
    base: String,
    /// Sent, not answered yet.
    sent: Option<String>,
    /// The line the daemon refused, from 1. Nothing can be saved until it is changed.
    pub marked: Option<usize>,
    pub error: Option<Shown>,
}

impl Rules {
    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        match msg {
            Msg::Select(place) => {
                if let Some(pair) = self.pairs.get(place) {
                    self.selected = Some(*pair);
                }
            }
            Msg::Edited(text) => {
                if let Some(draft) = self.draft_mut() {
                    draft.edit(text);
                }
            }
            Msg::Save => {
                let Some(pair) = self.selected else {
                    return Vec::new();
                };
                if let Some(draft) = self.draft_mut().filter(|draft| draft.can_save()) {
                    draft.sent = Some(draft.text.clone());
                    draft.error = None;
                    return vec![Effect::SetRules(pair, draft.text.clone())];
                }
            }
            Msg::Saved(pair, answer) => {
                let Some(draft) = self.drafts.get_mut(&pair) else {
                    return Vec::new();
                };
                let sent = draft.sent.take().unwrap_or_default();
                match answer {
                    Ok(()) => {
                        draft.base = sent;
                        self.applied += 1;
                    }
                    Err(error) => draft.refused(&error, &sent),
                }
            }
        }
        Vec::new()
    }

    pub(super) fn status(&mut self, status: &DaemonStatus) {
        let pairs = &status.pairs;
        self.drafts
            .retain(|id, _| pairs.iter().any(|pair| pair.pair_id == *id));
        for pair in pairs {
            let draft = self.drafts.entry(pair.pair_id).or_default();
            draft.daemon_has(&pair.rules_text);
        }
        self.pairs = pairs.iter().map(|pair| pair.pair_id).collect();
        let still_there = self.selected.filter(|id| self.drafts.contains_key(id));
        self.selected = still_there.or_else(|| pairs.first().map(|pair| pair.pair_id));
    }

    pub fn draft(&self) -> Option<&Draft> {
        self.drafts.get(&self.selected?)
    }

    fn draft_mut(&mut self) -> Option<&mut Draft> {
        self.drafts.get_mut(&self.selected?)
    }
}

impl Draft {
    pub fn can_save(&self) -> bool {
        self.marked.is_none() && self.sent.is_none() && self.text != self.base
    }

    pub fn saving(&self) -> bool {
        self.sent.is_some()
    }

    fn edit(&mut self, text: String) {
        if text == self.text {
            return;
        }
        if let Some(line) = self.marked {
            self.marked = follow(line, &self.text, &text);
            if self.marked.is_none() {
                self.error = None;
            } else if self.marked != Some(line) {
                self.error = self.marked.map(line_message);
            }
        }
        self.text = text;
    }

    /// The daemon's text goes into the field unless the user has changed it.
    fn daemon_has(&mut self, rules: &str) {
        if self.base == rules || self.sent.is_some() {
            return;
        }
        if self.text == self.base {
            rules.clone_into(&mut self.text);
            self.marked = None;
            self.error = None;
        }
        rules.clone_into(&mut self.base);
    }

    fn refused(&mut self, error: &ClientError, sent: &str) {
        self.error = Some(Shown::from(error));
        let ClientError::Control(ControlError::RulesInvalid { line }) = error else {
            return;
        };
        let line = usize::try_from(*line).unwrap_or(usize::MAX);
        if line == 0 || line > lines(sent).len() {
            return;
        }
        // The user may have gone on while the daemon checked.
        self.marked = follow(line, sent, &self.text);
        self.error = self.marked.map(line_message);
    }
}

fn line_message(line: usize) -> Shown {
    let line = u32::try_from(line).unwrap_or(u32::MAX);
    Shown::from(&ControlError::RulesInvalid { line })
}

fn lines(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

/// Where `line` of `old` is in `new`; `None` when it was changed or deleted.
fn follow(line: usize, old: &str, new: &str) -> Option<usize> {
    let (old, new) = (lines(old), lines(new));
    let same_before = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    if line <= same_before {
        return Some(line);
    }
    let same_after = (old.iter().rev().zip(new.iter().rev()))
        .take_while(|(a, b)| a == b)
        .count();
    let from_end = old.len().checked_sub(line)?;
    (from_end < same_after).then(|| new.len() - from_end)
}
