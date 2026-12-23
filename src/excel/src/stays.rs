//! What the engine would leave in its old place, or in a state no other program accepts. Such an edit is refused, with
//! the reason in words.

use std::sync::Arc;

use betteroffice_xlsx::{CellRange, CellRef, MAX_COLS, MAX_ROWS, SheetId, WorkbookModel};
use ooxml_opc::RetainedPackage;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use xlsx_ops::remap_proposal_formula;

use crate::area::cell;
use crate::edit::{Axis, Edit};
use crate::parts::{attribute, sheet_parts};

/// What the opened file has that the engine's own model does not tell.
#[derive(Default)]
pub(crate) struct Opened {
    pub names: Arc<[String]>,
    hidden: Vec<bool>,
    things: Vec<Thing>,
}

/// Something that names places and is not moved with them.
struct Thing {
    /// The sheet it is on, by its index in the opened file.
    sheet: u32,
    what: &'static str,
    areas: Vec<String>,
    formulas: Vec<String>,
}

impl Opened {
    pub fn read(file: &[u8], names: Arc<[String]>) -> Result<Self, String> {
        let package = RetainedPackage::new(Arc::from(file))?;
        let mut opened = Opened {
            hidden: vec![false; names.len()],
            names,
            things: Vec::new(),
        };
        for (name, hidden, part) in sheet_parts(&package)? {
            let Some(at) = opened.names.iter().position(|other| *other == name) else {
                continue;
            };
            opened.hidden[at] = hidden;
            if let Some(part) = part {
                let xml = package.read(part)?;
                let sheet = u32::try_from(at).unwrap_or(u32::MAX);
                things(after_cells(&xml), sheet, &mut opened.things);
            }
        }
        Ok(opened)
    }

    /// `sheets`: for each sheet of now, which one of the opened file it is.
    pub fn why_not(
        &self,
        model: &WorkbookModel,
        sheets: &[Option<u32>],
        edit: &Edit,
    ) -> Option<String> {
        match edit {
            Edit::Cells { sheet, cells } => {
                let has = |at: CellRef| cells.iter().any(|typed| cell(typed.row, typed.col) == at);
                let mut arrays = model.sheets.get(*sheet as usize)?.array_formulas();
                arrays
                    .find(|(anchor, area)| {
                        area.start != area.end
                            && !has(*anchor)
                            && cells
                                .iter()
                                .any(|typed| contains(area, cell(typed.row, typed.col)))
                    })
                    .map(|(anchor, _)| part_of_array(anchor))
            }
            Edit::Merge {
                sheet,
                area,
                merged: true,
            } => {
                let area = area.range();
                let mut tables = model.tables.iter();
                let table = tables
                    .find(|table| table.sheet == SheetId(*sheet) && meet(&table.range, &area));
                if let Some(table) = table {
                    return Some(format!(
                        "cells of the table {} cannot be merged",
                        table.name
                    ));
                }
                let mut arrays = model.sheets.get(*sheet as usize)?.array_formulas();
                arrays
                    .find(|(_, range)| meet(range, &area))
                    .map(|(anchor, _)| part_of_array(anchor))
            }
            Edit::RemoveSheet { index } => {
                let is_hidden = |sheet: &Option<u32>| {
                    sheet.is_some_and(|sheet| self.hidden.get(sheet as usize) == Some(&true))
                };
                let stay = |at: usize| at != *index as usize;
                let seen = (0..)
                    .zip(sheets)
                    .any(|(at, sheet)| stay(at) && !is_hidden(sheet));
                (!seen).then(|| "a workbook needs a sheet that can be seen".into())
            }
            Edit::Lines { .. } => self.left_behind(model, sheets, edit),
            _ => None,
        }
    }

    /// The engine moves everything with rows and columns but tables, conditional formatting, sparklines, protected
    /// ranges and scenarios. A table would lose its headings, and other programs would call the file damaged; the
    /// others would silently be about other cells.
    fn left_behind(
        &self,
        model: &WorkbookModel,
        sheets: &[Option<u32>],
        edit: &Edit,
    ) -> Option<String> {
        let Edit::Lines {
            sheet,
            axis,
            at,
            count,
            insert,
        } = *edit
        else {
            return None;
        };
        let moves = |area: &CellRange| match axis {
            Axis::Rows => area.end.row >= at && (area.start.row, area.end.row) != (0, MAX_ROWS - 1),
            Axis::Cols => area.end.col >= at && (area.start.col, area.end.col) != (0, MAX_COLS - 1),
        };
        let mut tables = model.tables.iter();
        if let Some(table) =
            tables.find(|table| table.sheet == SheetId(sheet) && moves(&table.range))
        {
            return Some(format!(
                "the table {} cannot move with the cells",
                table.name
            ));
        }
        let splits = |area: &CellRange| {
            let (from, to) = match axis {
                Axis::Rows => (area.start.row, area.end.row),
                Axis::Cols => (area.start.col, area.end.col),
            };
            let end = at.saturating_add(count);
            if insert {
                from < at && at <= to
            } else {
                at <= to && from < end && !(at <= from && to < end)
            }
        };
        let mut arrays = model.sheets.get(sheet as usize)?.array_formulas();
        if let Some((anchor, _)) = arrays.find(|(_, area)| splits(area)) {
            return Some(part_of_array(anchor));
        }

        // Nothing that names places in the opened file has moved since: that was refused each time. So both are looked
        // at as they were then.
        let then = (*sheets.get(sheet as usize)?)?;
        let op = Edit::Lines {
            sheet: then,
            axis,
            at,
            count,
            insert,
        }
        .op()?;
        self.things
            .iter()
            .filter(|thing| sheets.contains(&Some(thing.sheet)))
            .find(|thing| {
                let own = thing.sheet == then
                    && thing
                        .areas
                        .iter()
                        .flat_map(|areas| areas.split_whitespace())
                        .any(|place| CellRange::parse_a1(place).map_or(true, |area| moves(&area)));
                let on = SheetId(thing.sheet);
                own || thing.formulas.iter().any(|formula| {
                    remap_proposal_formula(formula, on, &self.names, &op).as_ref() != Some(formula)
                })
            })
            .map(|thing| {
                let on = self.names.get(thing.sheet as usize);
                let on = on.map_or("", String::as_str);
                format!("the {} of {on} cannot move with the cells", thing.what)
            })
    }
}

fn part_of_array(anchor: CellRef) -> String {
    format!(
        "these cells are a part of the array formula in {}",
        anchor.to_a1()
    )
}

fn contains(area: &CellRange, at: CellRef) -> bool {
    (area.start.row..=area.end.row).contains(&at.row)
        && (area.start.col..=area.end.col).contains(&at.col)
}

fn meet(one: &CellRange, other: &CellRange) -> bool {
    one.start.row <= other.end.row
        && other.start.row <= one.end.row
        && one.start.col <= other.end.col
        && other.start.col <= one.end.col
}

/// The end of a sheet's XML, where everything but the cells is. The cells may be a hundred megabytes.
fn after_cells(xml: &[u8]) -> &[u8] {
    const END: &[u8] = b"sheetData>";
    let end = xml.windows(END.len()).rposition(|part| part == END);
    end.map_or(xml, |end| &xml[end + END.len()..])
}

fn things(xml: &[u8], sheet: u32, found: &mut Vec<Thing>) {
    let mut reader = Reader::from_reader(xml);
    // It starts in the middle.
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_unmatched_ends = true;
    // Whether the last thing found is still open.
    let mut open = false;
    loop {
        let (element, empty) = match reader.read_event() {
            Ok(Event::Start(element)) => (element, false),
            Ok(Event::Empty(element)) => (element, true),
            Ok(Event::End(end)) => {
                if thing(end.local_name().as_ref()).is_some() {
                    open = false;
                }
                continue;
            }
            Ok(Event::Eof) | Err(_) => return,
            Ok(_) => continue,
        };
        let name = element.local_name();
        if let Some(what) = thing(name.as_ref()) {
            found.push(Thing {
                sheet,
                what,
                areas: attribute(&element, b"sqref").into_iter().collect(),
                formulas: Vec::new(),
            });
            open = !empty;
            continue;
        }
        let Some(last) = found.last_mut().filter(|_| open) else {
            continue;
        };
        match name.as_ref() {
            b"cfvo" => last.formulas.extend(attribute(&element, b"val")),
            b"inputCells" => last.areas.extend(attribute(&element, b"r")),
            b"formula" | b"f" if !empty => last.formulas.extend(text(&mut reader, &element)),
            b"sqref" if !empty => last.areas.extend(text(&mut reader, &element)),
            _ => {}
        }
    }
}

fn thing(element: &[u8]) -> Option<&'static str> {
    Some(match element {
        b"conditionalFormatting" => "conditional formatting",
        b"sparklineGroup" => "sparklines",
        b"protectedRange" => "protected ranges",
        b"scenario" => "scenarios",
        _ => return None,
    })
}

fn text(reader: &mut Reader<&[u8]>, element: &BytesStart<'_>) -> Option<String> {
    let raw = reader.read_text(element.name()).ok()?;
    let raw = std::str::from_utf8(&raw).ok()?;
    quick_xml::escape::unescape(raw).ok().map(Into::into)
}
