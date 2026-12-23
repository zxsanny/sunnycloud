//! One workbook as the edits in the log have made it. The server and every browser hold the same one, so everything here
//! gives the same result wherever it runs.

use std::sync::Arc;

use betteroffice_xlsx::{
    CalculationOptions, CellInput, CellRange, Error, MAX_COLS, MAX_ROWS, MutationResult, SheetId,
    Workbook, WorkbookModel,
};
use serde::{Deserialize, Serialize};

use crate::edit::{Axis, Edit, cell};
use crate::parts::with_names_as_referred;

/// Later edits an undo reads anew at most.
const MOST_REREAD: usize = 200;

/// Formulas with chance in them have to give everybody the same.
const SEED: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum BookError {
    #[error("not a workbook this engine reads: {0}")]
    Unreadable(Error),
    #[error("the workbook cannot be written: {0}")]
    Unwritable(Error),
}

/// Why an edit was not taken. The workbook is as before.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("it changes nothing")]
    Nothing,
    #[error("its place is not there any more")]
    PlaceGone,
    #[error("somebody has changed the same place since")]
    ChangedSince,
    #[error("it is too long ago")]
    TooLongAgo,
    #[error("{0}")]
    NotPossible(String),
}

impl Refusal {
    /// For the browser: one word, and for the engine's own reasons its text behind a colon.
    pub fn code(&self) -> String {
        match self {
            Refusal::Nothing => "nothing".into(),
            Refusal::PlaceGone => "gone".into(),
            Refusal::ChangedSince => "changed".into(),
            Refusal::TooLongAgo => "old".into(),
            Refusal::NotPossible(why) => format!("impossible: {why}"),
        }
    }
}

/// One line of the log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Picked by its author, who knows it by this after a lost connection.
    pub id: u64,
    pub act: Act,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Act {
    Edit(Edit),
    /// Takes the edit with this place in the log back.
    Undo(u64),
}

/// An edit that stands, as it reads among the others that do.
pub(crate) struct Standing {
    place: u64,
    pub(crate) edit: Edit,
    /// The engine has a step for it to undo.
    step: bool,
}

/// What an entry of the log did to the places in the workbook, for edits made before it was known.
struct Logged {
    shift: Option<Edit>,
    names: Arc<[String]>,
}

/// What an undo did.
pub(crate) struct Undone {
    pub shift: Option<Edit>,
    /// The edit that makes it again; none when its place is gone.
    pub again: Option<Edit>,
}

pub struct Book {
    workbook: Workbook,
    /// The place in the log of the first entry since the file.
    first: u64,
    /// The place of the first entry since the workbook was opened; an undo reaches back to here.
    opened_at: u64,
    /// An edit is new, not from the log: nobody has seen it saved yet.
    tries_saves: bool,
    /// The time in formulas, as Excel counts it: the same for everybody, however long the workbook is open.
    now: Option<f64>,
    log: Vec<Logged>,
    pub(crate) standing: Vec<Standing>,
    names_at_open: Arc<[String]>,
}

impl Book {
    /// `first`: how many entries of the log the file has in it.
    pub fn open(file: &[u8], first: u64) -> Result<Self, BookError> {
        // One that cannot be looked into gets its reason from the engine.
        let named = with_names_as_referred(file).unwrap_or(None);
        let file = named.as_deref().unwrap_or(file);
        // Programs write formulas without their results; those are worked out here.
        let options = CalculationOptions { now_serial: None };
        let workbook = Workbook::open_recalculating_stale(file, options, Some(SEED))
            .map_err(BookError::Unreadable)?;
        let names = names(&workbook);
        Ok(Book {
            names_at_open: names,
            workbook,
            first,
            opened_at: first,
            tries_saves: false,
            now: None,
            log: Vec::new(),
            standing: Vec::new(),
        })
    }

    /// The whole file as it is now. Parts nobody changed keep the bytes they came with.
    pub fn save(&self) -> Result<Vec<u8>, BookError> {
        self.workbook.save().map_err(BookError::Unwritable)
    }

    pub fn workbook(&self) -> &Workbook {
        &self.workbook
    }

    /// For a file that has the first `place` entries of the log in it already, opened first at `now`, in days since the
    /// end of 1899. Before any other is taken.
    pub fn starts_at(&mut self, place: u64, now: f64) {
        (self.first, self.opened_at) = (place, place);
        self.now = Some(now);
        // What was worked out on opening did not know the time.
        if !self.workbook.last_calculation().changed.is_empty() {
            self.workbook.recalculate_all(self.options());
        }
    }

    /// Opens its own saved file in its place, so that the steps to undo do not grow without end. Edits made on the
    /// workbook of before are still taken.
    pub fn renew(&mut self, file: &[u8]) -> Result<(), BookError> {
        let mut new = Book::open(file, self.seen())?;
        if let Some(now) = self.now {
            new.starts_at(new.first, now);
        }
        let old = usize::try_from(self.opened_at - self.first).unwrap_or(usize::MAX);
        self.log.drain(..old.min(self.log.len()));
        self.first = self.opened_at;
        self.opened_at = new.first;
        self.workbook = new.workbook;
        self.standing.clear();
        self.names_at_open = new.names_at_open;
        Ok(())
    }

    /// Names in the opened file of the sheets that people have taken out since.
    pub fn removed(&self) -> Vec<&str> {
        let mut sheets: Vec<Option<&str>> = self.names_at_open.iter().map(|n| Some(&**n)).collect();
        let mut removed = Vec::new();
        for standing in &self.standing {
            match &standing.edit {
                Edit::AddSheet { index, .. } => {
                    sheets.insert((*index as usize).min(sheets.len()), None);
                }
                Edit::RemoveSheet { index } if (*index as usize) < sheets.len() => {
                    removed.extend(sheets.remove(*index as usize));
                }
                _ => {}
            }
        }
        removed
    }

    /// How many entries of the log it has.
    pub fn seen(&self) -> u64 {
        self.first + self.log.len() as u64
    }

    /// Takes an edit whose author had seen `seen` entries of the log. What comes back is the entry for the log.
    pub fn propose(&mut self, seen: u64, entry: Entry) -> Result<Entry, Refusal> {
        let act = match entry.act {
            Act::Edit(edit) => {
                let since = seen
                    .checked_sub(self.first)
                    .and_then(|since| self.log.get(usize::try_from(since).ok()?..))
                    .ok_or(Refusal::TooLongAgo)?;
                let edit = since.iter().try_fold(edit, |edit, logged| {
                    let shift = logged.shift.as_ref();
                    shift.map_or(Some(edit.clone()), |shift| edit.after(shift, &logged.names))
                });
                Act::Edit(edit.ok_or(Refusal::PlaceGone)?)
            }
            undo @ Act::Undo(_) => undo,
        };
        let entry = Entry { id: entry.id, act };
        self.tries_saves = true;
        let taken = self.take(&entry);
        self.tries_saves = false;
        taken.map(|()| entry)
    }

    /// Takes the next entry of the log.
    pub fn take(&mut self, entry: &Entry) -> Result<(), Refusal> {
        self.follow(entry).map(drop)
    }

    pub(crate) fn follow(&mut self, entry: &Entry) -> Result<Undone, Refusal> {
        let names = self.names();
        let undone = match &entry.act {
            Act::Edit(edit) => {
                if self.apply_all(std::slice::from_ref(edit))? == [false] {
                    return Err(Refusal::Nothing);
                }
                self.standing.push(Standing {
                    place: self.seen(),
                    edit: edit.clone(),
                    step: true,
                });
                Undone {
                    shift: edit.moves().then(|| edit.clone()),
                    again: None,
                }
            }
            Act::Undo(place) => self.take_back(*place)?,
        };
        self.log.push(Logged {
            shift: undone.shift.clone(),
            names,
        });
        Ok(undone)
    }

    /// The workbook as if the edit had never been, and everything since had.
    fn take_back(&mut self, place: u64) -> Result<Undone, Refusal> {
        let from = self
            .standing
            .iter()
            .position(|standing| standing.place == place)
            .filter(|from| self.standing.len() - from <= MOST_REREAD)
            .ok_or(Refusal::TooLongAgo)?;
        for at in (from..self.standing.len()).rev() {
            if self.standing[at].step
                && let Err(error) = self.step_back()
            {
                self.replay(at + 1)?;
                return Err(error);
            }
        }
        let reread = self.reread(from).and_then(|(later, undone)| {
            let steps = self.apply_all(&later)?;
            Ok((later, steps, undone))
        });
        let (later, steps, undone) = match reread {
            Ok(reread) => reread,
            Err(error) => {
                self.replay(from)?;
                return Err(error);
            }
        };
        self.standing.remove(from);
        for ((standing, edit), step) in self.standing[from..].iter_mut().zip(later).zip(steps) {
            (standing.edit, standing.step) = (edit, step);
        }
        Ok(undone)
    }

    /// All of them, or none.
    fn apply_all(&mut self, edits: &[Edit]) -> Result<Vec<bool>, Refusal> {
        let mut steps = Vec::new();
        let done = edits.iter().try_for_each(|edit| {
            steps.push(self.apply(edit)?);
            Ok(())
        });
        let done = done.and_then(|()| self.try_save());
        if let Err(error) = done {
            for _ in steps.iter().filter(|step| **step) {
                self.step_back()?;
            }
            return Err(error);
        }
        Ok(steps)
    }

    /// An edit after which the file could not be written any more must not get into the log.
    fn try_save(&self) -> Result<(), Refusal> {
        if self.tries_saves
            && let Err(error) = self.workbook.save()
        {
            return Err(Refusal::NotPossible(error.to_string()));
        }
        Ok(())
    }

    /// The edits after `from` as they read without it, what its going does to places, and the edit itself after them
    /// all. The workbook stands just before `from`.
    fn reread(&self, from: usize) -> Result<(Vec<Edit>, Undone), Refusal> {
        let gone = self.standing[from].edit.clone();
        let mut shift = gone.back(&self.names());
        let mut own = (!gone.moves()).then(|| gone.clone());
        let mut again = Some(gone.clone());
        let mut later = Vec::new();
        let mut with = names_after(&self.names(), &gone);
        let mut without = self.names().to_vec();
        for standing in &self.standing[from + 1..] {
            let edit = &standing.edit;
            if own.as_ref().is_some_and(|own| own.meets(edit)) {
                return Err(Refusal::ChangedSince);
            }
            let reread = match &shift {
                Some(shift) => edit.after(shift, &with).ok_or(Refusal::ChangedSince)?,
                None => edit.clone(),
            };
            if edit.moves() {
                if let Some(before) = shift {
                    shift = Some(before.after(edit, &with).ok_or(Refusal::ChangedSince)?);
                }
                if let Some(before) = own {
                    own = Some(before.after(edit, &with).ok_or(Refusal::ChangedSince)?);
                }
            }
            if reread.moves() {
                again = again.and_then(|again| again.after(&reread, &without));
            }
            with = names_after(&with, edit);
            without = names_after(&without, &reread);
            later.push(reread);
        }
        Ok((later, Undone { shift, again }))
    }

    /// Applies the standing edits from `from` on again, after their steps were undone.
    fn replay(&mut self, from: usize) -> Result<(), Refusal> {
        for at in from..self.standing.len() {
            let edit = self.standing[at].edit.clone();
            self.apply(&edit)?;
        }
        Ok(())
    }

    /// Whether the engine has a step to undo now; an edit that changes nothing leaves none.
    pub(crate) fn apply(&mut self, edit: &Edit) -> Result<bool, Refusal> {
        let options = self.options();
        let done = match edit {
            Edit::Cells { sheet, cells } => {
                let copied: Vec<bool> = cells.iter().map(|typed| typed.copied).collect();
                let inputs: Vec<CellInput> = cells
                    .iter()
                    .map(|typed| CellInput {
                        cell: cell(typed.row, typed.col),
                        input: typed.input.clone(),
                    })
                    .collect();
                self.workbook
                    .edit_pasted_cells(SheetId(*sheet), &inputs, &copied, options)
            }
            edit => {
                if let Some(why) = left_behind(self.workbook.model(), edit) {
                    return Err(Refusal::NotPossible(why));
                }
                self.workbook
                    .apply_ops(edit.op().into_iter().collect(), options)
            }
        };
        done.map(|done: MutationResult| done.applied)
            .map_err(|error| Refusal::NotPossible(error.to_string()))
    }

    fn options(&self) -> CalculationOptions {
        CalculationOptions {
            now_serial: self.now,
        }
    }

    pub(crate) fn step_back(&mut self) -> Result<(), Refusal> {
        let options = self.options();
        self.workbook
            .undo(options)
            .map(drop)
            .map_err(|error| Refusal::NotPossible(error.to_string()))
    }

    pub(crate) fn names(&self) -> Arc<[String]> {
        names(&self.workbook)
    }
}

fn names(workbook: &Workbook) -> Arc<[String]> {
    let sheets = &workbook.model().sheets;
    sheets.iter().map(|sheet| sheet.name.clone()).collect()
}

/// The names of the sheets after an edit.
pub(crate) fn names_after(names: &[String], edit: &Edit) -> Vec<String> {
    let mut names = names.to_vec();
    match edit {
        Edit::AddSheet { index, name } => {
            let index = (*index as usize).min(names.len());
            names.insert(index, name.clone());
        }
        Edit::RemoveSheet { index } if (*index as usize) < names.len() => {
            names.remove(*index as usize);
        }
        Edit::RenameSheet { sheet, name } => {
            if let Some(old) = names.get_mut(*sheet as usize) {
                old.clone_from(name);
            }
        }
        _ => {}
    }
    names
}

/// What an edit of rows or columns would leave in its old place. The engine moves everything with them but tables and
/// conditional formatting: a table would lose its headings, and other programs would call the file damaged.
pub(crate) fn left_behind(model: &WorkbookModel, edit: &Edit) -> Option<String> {
    let Edit::Lines {
        sheet, axis, at, ..
    } = *edit
    else {
        return None;
    };
    let moves = |area: &CellRange| match axis {
        Axis::Rows => area.end.row >= at && (area.start.row, area.end.row) != (0, MAX_ROWS - 1),
        Axis::Cols => area.end.col >= at && (area.start.col, area.end.col) != (0, MAX_COLS - 1),
    };
    let mut tables = model.tables.iter();
    if let Some(table) = tables.find(|table| table.sheet == SheetId(sheet) && moves(&table.range)) {
        return Some(format!(
            "the table {} cannot move with the cells",
            table.name
        ));
    }
    let formats = &model.sheets.get(sheet as usize)?.conditional_formats;
    formats
        .iter()
        .flat_map(|group| group.sqref.split_whitespace())
        .find(|place| CellRange::parse_a1(place).map_or(true, |area| moves(&area)))
        .map(|place| format!("the conditional formatting of {place} cannot move with the cells"))
}
