//! One person's copy of the workbook: the server's, and on top of it the edits the server has not confirmed yet.

use std::collections::VecDeque;

use betteroffice_xlsx::NumberFormatMutation;

use crate::area::Area;
use crate::book::{Act, Book, Entry, Refusal, Undone, names_after};
use crate::edit::Edit;

struct Pending {
    entry: Entry,
    /// It is in the workbook, as a step the engine can undo.
    shown: bool,
    /// Its place went while it was on its way.
    lost: bool,
}

pub struct Copy {
    book: Book,
    pending: VecDeque<Pending>,
    /// The first pending one is on its way.
    flying: bool,
    /// Places in the log of this person's edits that stand.
    own: Vec<u64>,
    /// What this person has undone, as it reads now.
    undone: Vec<Edit>,
    given_up: usize,
    /// What each thing from the server did to the places this person sees, the last ones.
    moves: VecDeque<Moves>,
    /// How many there have been.
    version: u64,
}

/// On sheets with these names, these edits happened.
struct Moves {
    names: Vec<String>,
    edits: Vec<Edit>,
}

/// More than arrive while a page draws.
const MOST_MOVES: usize = 200;

/// What an entry from the server did here.
#[derive(Debug, PartialEq, Eq)]
pub enum Followed {
    Fine,
    /// The server took what this copy cannot: it is not the server's workbook any more and has to be fetched again.
    Apart,
}

impl Copy {
    pub fn new(book: Book) -> Self {
        Copy {
            book,
            pending: VecDeque::new(),
            flying: false,
            own: Vec::new(),
            undone: Vec::new(),
            given_up: 0,
            moves: VecDeque::new(),
            version: 0,
        }
    }

    pub fn book(&self) -> &Book {
        &self.book
    }

    /// Whether everything this person did is confirmed.
    pub fn settled(&self) -> bool {
        self.pending.is_empty()
    }

    /// Shows the edit at once; the server hears of it with [`Copy::to_send`].
    pub fn edit(&mut self, id: u64, edit: Edit) -> Result<(), Refusal> {
        self.show(id, edit)?;
        self.undone.clear();
        Ok(())
    }

    fn show(&mut self, id: u64, edit: Edit) -> Result<(), Refusal> {
        if !self.book.apply(&edit)? {
            return Err(Refusal::Nothing);
        }
        let act = Act::Edit(edit);
        self.pending.push_back(Pending {
            entry: Entry { id, act },
            shown: true,
            lost: false,
        });
        Ok(())
    }

    /// Asks for this person's last edit to be taken back. Shown when the server has done it. `false` when there is
    /// nothing to undo, or an edit is still unconfirmed.
    pub fn undo(&mut self, id: u64) -> bool {
        let Some(place) = self.own.last().filter(|_| self.settled()) else {
            return false;
        };
        let act = Act::Undo(*place);
        self.pending.push_back(Pending {
            entry: Entry { id, act },
            shown: false,
            lost: false,
        });
        true
    }

    /// Makes what was undone last again. `false` as for [`Copy::undo`].
    pub fn redo(&mut self, id: u64) -> Result<bool, Refusal> {
        if !self.settled() {
            return Ok(false);
        }
        let Some(edit) = self.undone.pop() else {
            return Ok(false);
        };
        self.show(id, edit)?;
        Ok(true)
    }

    pub fn can_undo(&self) -> bool {
        !self.own.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    /// The next edit for the server, and how much of the log its author had seen. One is on its way at a time.
    pub fn to_send(&mut self) -> Option<(u64, &Entry)> {
        if self.flying {
            return None;
        }
        let first = self.pending.front()?;
        self.flying = true;
        Some((self.book.seen(), &first.entry))
    }

    /// The connection is new: what was on its way may not have arrived.
    pub fn send_again(&mut self) {
        self.flying = false;
    }

    /// How many of this person's edits were given up because their place went, since the last time this was asked.
    pub fn given_up(&mut self) -> usize {
        std::mem::take(&mut self.given_up)
    }

    /// Counts what has come from the server. A page that drew an older version means the places it drew.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// An edit made by somebody who saw `version`, as it reads now. None when its place went.
    pub fn read_now(&self, version: u64, mut edit: Edit) -> Option<Edit> {
        let since = usize::try_from(self.version - version.min(self.version)).ok()?;
        let from = self.moves.len().checked_sub(since)?;
        for Moves { names, edits } in self.moves.iter().skip(from) {
            edit = pass(&edit, edits, names.clone())?.0;
        }
        Some(edit)
    }

    /// Where cells are that this person saw in `version`. None when they went.
    pub fn moved(&self, version: u64, sheet: u32, area: Area) -> Option<(u32, Area)> {
        let format = NumberFormatMutation::Automatic;
        let place = Edit::Format {
            sheet,
            area,
            format,
        };
        match self.read_now(version, place)? {
            Edit::Format { sheet, area, .. } => Some((sheet, area)),
            _ => None,
        }
    }

    /// The next entry of the log, somebody else's or this person's own.
    pub fn follow(&mut self, entry: &Entry) -> Followed {
        if self.hide().is_err() {
            return Followed::Apart;
        }
        let place = self.book.seen();
        let names = self.book.names();
        let Ok(Undone { shift, again }) = self.book.follow(entry) else {
            return Followed::Apart;
        };
        if let Some(shift) = &shift {
            self.undone = std::mem::take(&mut self.undone)
                .into_iter()
                .filter_map(|edit| edit.after(shift, &names))
                .collect();
        }
        let own = self
            .pending
            .front()
            .is_some_and(|first| first.entry.id == entry.id);
        if own {
            self.pending.pop_front();
            self.flying = false;
        }
        let mut below = shift;
        match entry.act {
            Act::Edit(_) if own => {
                self.own.push(place);
                // The edits after it were made with it there.
                below = None;
            }
            Act::Undo(of) if own => {
                self.own.retain(|own| *own != of);
                self.undone.extend(again);
            }
            _ => {}
        }
        self.show_again(below, names.to_vec());
        Followed::Fine
    }

    /// The edit that was on its way is the next entry of the log, as this copy reads it.
    pub fn confirmed(&mut self) -> Followed {
        let Some(first) = self.pending.front() else {
            return Followed::Apart;
        };
        let entry = first.entry.clone();
        self.follow(&entry)
    }

    /// The server did not take the edit that was on its way.
    pub fn refused(&mut self) -> Followed {
        // It had arrived before the connection was lost, came back as an entry of the log, and was sent again.
        if !self.flying {
            return Followed::Fine;
        }
        if self.hide().is_err() {
            return Followed::Apart;
        }
        self.flying = false;
        let Some(first) = self.pending.pop_front() else {
            return Followed::Apart;
        };
        let names = self.book.names();
        match first.entry.act {
            Act::Edit(edit) if !first.lost => {
                self.show_again(edit.back(&names), names_after(&names, &edit));
            }
            act => {
                // Asked for again it would be refused again, and those before it never reached.
                if let Act::Undo(of) = act {
                    self.own.retain(|own| *own != of);
                }
                self.show_again(None, names.to_vec());
            }
        }
        Followed::Fine
    }

    /// Takes the pending edits out of the workbook, which then is the server's.
    fn hide(&mut self) -> Result<(), Refusal> {
        for pending in self.pending.iter_mut().rev() {
            if std::mem::take(&mut pending.shown) {
                self.book.step_back()?;
            }
        }
        Ok(())
    }

    /// Puts the pending edits on top of the log again. `below` is what has happened under the first of them, which was
    /// made on sheets with these `names`.
    fn show_again(&mut self, below: Option<Edit>, mut names: Vec<String>) {
        let mut shifts: Vec<Edit> = below.into_iter().collect();
        for (at, mut pending) in std::mem::take(&mut self.pending).into_iter().enumerate() {
            if pending.lost {
                self.pending.push_back(pending);
                continue;
            }
            let Act::Edit(edit) = &pending.entry.act else {
                self.pending.push_back(pending);
                continue;
            };
            let made_on = names_after(&names, edit);
            if let Some((now, after)) = pass(edit, &shifts, names.clone()) {
                pending.shown = self.book.apply(&now) == Ok(true);
                pending.entry.act = Act::Edit(now);
                self.pending.push_back(pending);
                shifts = after;
            } else {
                shifts.splice(0..0, edit.back(&names));
                self.given_up += 1;
                // The server refuses the one on its way for the same reason, and says so.
                if at == 0 && self.flying {
                    pending.lost = true;
                    self.pending.push_back(pending);
                }
            }
            names = made_on;
        }
        self.version += 1;
        self.moves.push_back(Moves {
            names,
            edits: shifts,
        });
        if self.moves.len() > MOST_MOVES {
            self.moves.pop_front();
        }
    }
}

/// The edit after all of `shifts`, and those after it. None when its place is gone.
fn pass(edit: &Edit, shifts: &[Edit], mut names: Vec<String>) -> Option<(Edit, Vec<Edit>)> {
    let mut edit = edit.clone();
    let mut after = Vec::new();
    for shift in shifts {
        let now = edit.after(shift, &names)?;
        after.extend(shift.around(&edit, &names));
        names = names_after(&names, shift);
        edit = now;
    }
    Some((edit, after))
}
