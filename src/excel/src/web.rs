//! What the page's Worker calls (contract `live_edit.md`, "A workbook"). Structured answers are JSON.

use betteroffice_xlsx::{
    MAX_COLS, MAX_ROWS, ReadRequest, SelectionDirection, SelectionFormatting, Sheet, SheetId,
    Viewport, XlsxSheetVisibility, translate_formula,
};
use serde::{Deserialize, Serialize};
use serde_json::{from_slice, from_str, to_string, to_vec};
use wasm_bindgen::prelude::*;
use xlsx_render::display_text;

use crate::area::cell;
use crate::{Area, Book, Copy, Edit, Entry, Followed, Refusal, Typed};

/// Cells looked at or changed at once, at most; the engine's own limit for looks.
const MOST_CELLS: u64 = 100_000;
/// Pixels of empty sheet to scroll into below and beside the content.
const ROOM: f32 = 600.0;

#[wasm_bindgen]
pub struct Sheets {
    copy: Copy,
}

#[derive(Serialize)]
struct Frame<'a, T: Serialize> {
    list: &'a T,
    width: f32,
    height: f32,
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Serialize)]
struct Look {
    area: Area,
    row: u32,
    col: u32,
    merged: bool,
    input: String,
    formatting: Option<SelectionFormatting>,
}

#[derive(Serialize)]
struct Tab {
    name: String,
    hidden: bool,
    editable: bool,
}

#[derive(Serialize)]
struct Copied {
    /// As shown, for other programs.
    text: Vec<Vec<String>>,
    /// As typed, for this workbook.
    inputs: Vec<Vec<String>>,
}

/// Cells to fill, with formulas moved from `from` when they were copied in this workbook.
#[derive(Deserialize)]
struct Pasted {
    sheet: u32,
    row: u32,
    col: u32,
    from: Option<(u32, u32)>,
    rows: Vec<Vec<String>>,
}

#[derive(Deserialize, Serialize)]
struct Place {
    sheet: u32,
    area: Area,
}

fn text(error: impl ToString) -> JsError {
    JsError::new(&error.to_string())
}

/// One part behind its length, and the rest.
fn part(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = bytes.split_first_chunk()?;
    rest.split_at_checked(usize::try_from(u32::from_le_bytes(*length)).ok()?)
}

#[wasm_bindgen]
impl Sheets {
    /// Opens the `State` the server sent.
    #[wasm_bindgen(constructor)]
    pub fn new(state: &[u8]) -> Result<Sheets, JsError> {
        let cut = || JsError::new("the state is cut off");
        let (at, rest) = state.split_first_chunk().ok_or_else(cut)?;
        let (now, rest) = rest.split_first_chunk().ok_or_else(cut)?;
        let (file, log) = part(rest).ok_or_else(cut)?;
        let at = u64::from_le_bytes(*at);
        let mut book = Book::open(file, at).map_err(text)?;
        book.starts_at(at, f64::from_le_bytes(*now));
        let mut sheets = Sheets {
            copy: Copy::new(book),
        };
        if !sheets.follow_all(log)? {
            return Err(JsError::new("the log does not fit the file"));
        }
        Ok(sheets)
    }

    /// Takes the edits of a `State` without a file: what this copy missed. `false` when it has to be opened anew.
    pub fn missed(&mut self, state: &[u8]) -> Result<bool, JsError> {
        let cut = || JsError::new("the state is cut off");
        let (_, rest) = state.split_at_checked(16).ok_or_else(cut)?;
        let (file, log) = part(rest).ok_or_else(cut)?;
        if !file.is_empty() {
            return Ok(false);
        }
        self.copy.send_again();
        self.follow_all(log)
    }

    fn follow_all(&mut self, mut log: &[u8]) -> Result<bool, JsError> {
        while !log.is_empty() {
            let (entry, rest) = part(log).ok_or_else(|| JsError::new("the log is cut off"))?;
            if !self.follow(entry)? {
                return Ok(false);
            }
            log = rest;
        }
        Ok(true)
    }

    /// The state vector for `Join`.
    pub fn seen(&self) -> Vec<u8> {
        self.copy.book().seen().to_le_bytes().to_vec()
    }

    /// The payload of `Edit` for the next edit, if one is to go out now.
    pub fn to_send(&mut self) -> Result<Option<Vec<u8>>, JsError> {
        let Some((seen, entry)) = self.copy.to_send() else {
            return Ok(None);
        };
        let mut payload = seen.to_le_bytes().to_vec();
        payload.extend(to_vec(entry).map_err(text)?);
        Ok(Some(payload))
    }

    /// `false`, here and below: this copy is not the server's any more and has to be opened anew.
    pub fn follow(&mut self, entry: &[u8]) -> Result<bool, JsError> {
        let entry: Entry = from_slice(entry).map_err(text)?;
        Ok(self.copy.follow(&entry) == Followed::Fine)
    }

    pub fn confirmed(&mut self) -> bool {
        self.copy.confirmed() == Followed::Fine
    }

    pub fn refused(&mut self) -> bool {
        self.copy.refused() == Followed::Fine
    }

    /// An edit by somebody who saw `version` of the workbook. Why it is not possible, as in `Refused`; nothing when it
    /// is made.
    pub fn edit(&mut self, id: u32, version: u32, edit: &str) -> Result<Option<String>, JsError> {
        let edit = from_str(edit).map_err(text)?;
        Ok(self.make(id, version, edit))
    }

    fn make(&mut self, id: u32, version: u32, edit: Edit) -> Option<String> {
        let Some(mut edit) = self.copy.read_now(version.into(), edit) else {
            return Some(Refusal::PlaceGone.code());
        };
        if let Edit::Style { sheet, area, .. } | Edit::Format { sheet, area, .. } = &mut edit {
            *area = self.within(SheetId(*sheet), *area);
        }
        if let Edit::Cells { sheet, cells } = &mut edit
            && let [typed] = cells.as_mut_slice()
            && let Ok(sheet) = self.copy.book().workbook().sheet(SheetId(*sheet))
        {
            // What a merged cell shows is in its first one.
            let place = Area::cell(typed.row, typed.col);
            if let Some(whole) = sheet.merges.iter().find_map(|merge| place.with(*merge)) {
                (typed.row, typed.col) = (whole.row, whole.col);
            }
        }
        self.copy.edit(self.id(id), edit).err().map(|no| no.code())
    }

    /// Counts what has come from the server.
    pub fn version(&self) -> u32 {
        // A room would have to live for years to get there.
        u32::try_from(self.copy.version()).unwrap_or(u32::MAX)
    }

    pub fn undo(&mut self, id: u32) -> bool {
        let id = self.id(id);
        self.copy.undo(id)
    }

    /// Why it is not possible; nothing when it is made, or there is nothing to make again.
    pub fn redo(&mut self, id: u32) -> Option<String> {
        let id = self.id(id);
        self.copy.redo(id).err().map(|no| no.code())
    }

    /// Unlike any other edit's: `random` tells people apart, the place in the log one person's edits.
    fn id(&self, random: u32) -> u64 {
        (self.copy.book().seen() << 32) | u64::from(random)
    }

    pub fn can_undo(&self) -> bool {
        self.copy.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.copy.can_redo()
    }

    pub fn settled(&self) -> bool {
        self.copy.settled()
    }

    /// Edits lost because somebody deleted their place, since the last call.
    pub fn given_up(&mut self) -> usize {
        self.copy.given_up()
    }

    /// Where `{sheet, area}` of `version` is now; nothing when it went.
    pub fn moved(&self, version: u32, place: &str) -> Result<Option<String>, JsError> {
        let place: Place = from_str(place).map_err(text)?;
        let moved = self.copy.moved(version.into(), place.sheet, place.area);
        moved
            .map(|(sheet, area)| to_string(&Place { sheet, area }).map_err(text))
            .transpose()
    }

    /// The sheets in their order, each with its name, whether it is hidden and whether it can be edited.
    pub fn sheets(&self) -> Result<String, JsError> {
        let read = self
            .copy
            .book()
            .workbook()
            .read_cells(&ReadRequest::default());
        let refused = |_| JsError::new("the engine did not list the sheets");
        let sheets = read.map_err(text)?.map_err(refused)?.sheets;
        let tabs: Vec<Tab> = sheets
            .into_iter()
            .map(|sheet| Tab {
                hidden: sheet.visibility != XlsxSheetVisibility::Visible,
                editable: sheet.editable,
                name: sheet.name,
            })
            .collect();
        to_string(&tabs).map_err(text)
    }

    /// What to draw of a sheet scrolled to `x`, `y`, and how far it scrolls.
    pub fn frame(
        &self,
        sheet: u32,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) -> Result<String, JsError> {
        let workbook = self.copy.book().workbook();
        let sheet = SheetId(sheet);
        let view = Viewport {
            x,
            y,
            width,
            height,
        };
        let list = workbook.display_list_for(sheet, &view).map_err(text)?;
        let info = workbook.sheet_info_for(sheet).map_err(text)?;
        to_string(&Frame {
            list: &list,
            width: info.content_width.max(x + width) + ROOM,
            height: info.content_height.max(y + height) + ROOM,
        })
        .map_err(text)
    }

    /// `[x, y, width, height]` of a cell on the whole sheet.
    pub fn place_of(&self, sheet: u32, row: u32, col: u32) -> Result<Vec<f32>, JsError> {
        let rect = self
            .copy
            .book()
            .workbook()
            .cell_rect(SheetId(sheet), cell(row, col));
        let rect = rect.map_err(text)?;
        Ok(vec![rect.x, rect.y, rect.w, rect.h])
    }

    /// All there is to say about a selection that started at one of its cells: the cells with every merged one whole,
    /// what stands in the first, how it looks, and whether it is merged.
    pub fn look(&self, sheet: u32, row: u32, col: u32, area: &str) -> Result<String, JsError> {
        let mut area: Area = from_str(area).map_err(text)?;
        let workbook = self.copy.book().workbook();
        let sheet = SheetId(sheet);
        let merges = &workbook.sheet(sheet).map_err(text)?.merges;
        let mut merged = false;
        // One merged cell may reach the next.
        while let Some(wider) = merges.iter().find_map(|merge| area.with(*merge)) {
            area = wider;
        }
        let start = Area::cell(row, col);
        let start = merges.iter().find_map(|merge| {
            let whole = start.with(*merge)?;
            merged = true;
            Some(whole)
        });
        let (row, col) = start.map_or((row, col), |start| (start.row, start.col));
        let within = self.within(sheet, area);
        let formatting = workbook.selection_formatting(sheet, within.range());
        to_string(&Look {
            input: workbook.cell(sheet, cell(row, col)).map_err(text)?.input,
            area,
            row,
            col,
            merged,
            // Of too many cells nothing is known.
            formatting: formatting.ok(),
        })
        .map_err(text)
    }

    /// The part of a selection of whole rows or columns that people can see something in.
    fn within(&self, sheet: SheetId, area: Area) -> Area {
        let cells = |from: u32, to: u32| u64::from(to.saturating_sub(from)) + 1;
        if cells(area.row, area.to_row) * cells(area.col, area.to_col) <= MOST_CELLS {
            return area;
        }
        let used = self.copy.book().workbook().sheet(sheet);
        let used = used.ok().and_then(Sheet::used_range);
        let (row, col) = used.map_or((0, 0), |used| (used.end.row, used.end.col));
        Area {
            to_row: area.to_row.min(row.max(area.row).max(999)),
            to_col: area.to_col.min(col.max(area.col).max(25)),
            ..area
        }
    }

    /// The cell an arrow key leads to, `[row, col]`; `far` for the end of the filled cells.
    pub fn step(
        &self,
        sheet: u32,
        row: u32,
        col: u32,
        way: Way,
        far: bool,
    ) -> Result<Vec<u32>, JsError> {
        let workbook = self.copy.book().workbook();
        let sheet = SheetId(sheet);
        if far {
            let direction = match way {
                Way::Up => SelectionDirection::Up,
                Way::Down => SelectionDirection::Down,
                Way::Left => SelectionDirection::Left,
                Way::Right => SelectionDirection::Right,
            };
            let data = workbook.selection_data(sheet, cell(row, col), Some(direction));
            if let Some(edge) = data.map_err(text)?.edge {
                return Ok(vec![edge.row, edge.col]);
            }
        }
        let merges = &workbook.sheet(sheet).map_err(text)?.merges;
        let merge = merges.iter().find(|merge| merge.contains(cell(row, col)));
        let (mut row, mut col) = match (way, merge) {
            (Way::Down, Some(merge)) => (merge.end.row, col),
            (Way::Right, Some(merge)) => (row, merge.end.col),
            (Way::Up, Some(merge)) => (merge.start.row, col),
            (Way::Left, Some(merge)) => (row, merge.start.col),
            (_, None) => (row, col),
        };
        let from = (row, col);
        // Past hidden lines.
        for _ in 0..MOST_CELLS {
            let next = match way {
                Way::Up => row.checked_sub(1).map(|row| (row, col)),
                Way::Left => col.checked_sub(1).map(|col| (row, col)),
                Way::Down => (row + 1 < MAX_ROWS).then_some((row + 1, col)),
                Way::Right => (col + 1 < MAX_COLS).then_some((row, col + 1)),
            };
            let Some(next) = next else { break };
            (row, col) = next;
            let place = workbook.cell_rect(sheet, cell(row, col)).map_err(text)?;
            if place.w > 0.0 && place.h > 0.0 {
                return Ok(vec![row, col]);
            }
        }
        Ok(vec![from.0, from.1])
    }

    /// Empties the filled cells of an area. As [`Sheets::edit`].
    pub fn clear(
        &mut self,
        id: u32,
        version: u32,
        sheet: u32,
        area: &str,
    ) -> Result<Option<String>, JsError> {
        let area: Area = from_str(area).map_err(text)?;
        let Some((sheet, area)) = self.copy.moved(version.into(), sheet, area) else {
            return Ok(Some(Refusal::PlaceGone.code()));
        };
        let found = self.copy.book().workbook().sheet(SheetId(sheet));
        let cells: Vec<Typed> = found
            .map_err(text)?
            .iter_cells()
            .filter(|(at, _)| area.range().contains(*at))
            .map(|(at, _)| Typed {
                row: at.row,
                col: at.col,
                input: String::new(),
                copied: false,
            })
            .collect();
        if cells.is_empty() {
            return Ok(Some(Refusal::Nothing.code()));
        }
        Ok(self.make(id, self.version(), Edit::Cells { sheet, cells }))
    }

    /// The whole file, with what the server has not confirmed.
    pub fn save(&self) -> Result<Vec<u8>, JsError> {
        self.copy.book().save().map_err(text)
    }

    pub fn copied(&self, sheet: u32, area: &str) -> Result<String, JsError> {
        let area: Area = from_str(area).map_err(text)?;
        let area = self.within(SheetId(sheet), area);
        let lines = |from: u32, to: u32| u64::from(to.saturating_sub(from)) + 1;
        if lines(area.row, area.to_row) * lines(area.col, area.to_col) > MOST_CELLS {
            return Err(JsError::new("too many cells"));
        }
        let workbook = self.copy.book().workbook();
        let sheet = SheetId(sheet);
        let cells = workbook.range_cells(sheet, area.range()).map_err(text)?;
        let model = workbook.model();
        let shown = workbook.sheet(sheet).map_err(text)?;
        let look = |at| {
            shown.cell(at).map_or_else(String::new, |cell| {
                display_text(&model.styles, model.date_system, cell)
            })
        };
        let texts = cells
            .iter()
            .map(|row| row.iter().map(|cell| look(cell.cell)).collect());
        to_string(&Copied {
            text: texts.collect(),
            inputs: cells
                .iter()
                .map(|row| row.iter().map(|cell| cell.input.clone()).collect())
                .collect(),
        })
        .map_err(text)
    }

    /// As [`Sheets::edit`].
    pub fn paste(
        &mut self,
        id: u32,
        version: u32,
        pasted: &str,
    ) -> Result<Option<String>, JsError> {
        let pasted: Pasted = from_str(pasted).map_err(text)?;
        let mut cells = Vec::new();
        for (row, inputs) in (pasted.row..).zip(pasted.rows) {
            for (col, input) in (pasted.col..).zip(inputs) {
                let mut typed = Typed {
                    row,
                    col,
                    input,
                    copied: false,
                };
                if let Some((from_row, from_col)) = pasted.from
                    && let Some(formula) = typed.input.strip_prefix('=')
                {
                    let from = cell(from_row + row - pasted.row, from_col + col - pasted.col);
                    let moved = translate_formula(formula, from, cell(row, col)).map_err(text)?;
                    typed.input = format!("={moved}");
                    typed.copied = true;
                }
                cells.push(typed);
            }
        }
        let sheet = pasted.sheet;
        Ok(self.make(id, version, Edit::Cells { sheet, cells }))
    }

    /// The bytes of a picture that `frame` names.
    pub fn picture(&self, id: &str) -> Result<Vec<u8>, JsError> {
        self.copy.book().workbook().media_bytes(id).map_err(text)
    }
}
