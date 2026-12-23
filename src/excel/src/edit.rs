//! One change of a workbook, and how it reads after another one that happened first.

use betteroffice_xlsx::{CellRange, CellRef, NumberFormatMutation, Op, SheetId, StylePatch};
use serde::{Deserialize, Serialize};
use xlsx_ops::remap_proposal_formula;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Edit {
    Cells {
        sheet: u32,
        cells: Vec<Typed>,
    },
    /// Rows or columns in or out.
    Lines {
        sheet: u32,
        axis: Axis,
        at: u32,
        count: u32,
        insert: bool,
    },
    /// Height of rows, width of columns; none for the usual one.
    Size {
        sheet: u32,
        axis: Axis,
        at: u32,
        size: Option<f64>,
    },
    Style {
        sheet: u32,
        area: Area,
        patch: StylePatch,
    },
    Format {
        sheet: u32,
        area: Area,
        format: NumberFormatMutation,
    },
    Merge {
        sheet: u32,
        area: Area,
        merged: bool,
    },
    AddSheet {
        index: u32,
        name: String,
    },
    RemoveSheet {
        index: u32,
    },
    RenameSheet {
        sheet: u32,
        name: String,
    },
}

/// What a person typed into a cell; empty clears it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Typed {
    pub row: u32,
    pub col: u32,
    pub input: String,
    /// A formula that came from another cell of this workbook, not from a keyboard.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub copied: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Axis {
    Rows,
    Cols,
}

/// Cells from the first to the last, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Area {
    pub row: u32,
    pub col: u32,
    pub to_row: u32,
    pub to_col: u32,
}

impl Area {
    pub(crate) fn range(self) -> CellRange {
        CellRange::new(cell(self.row, self.col), cell(self.to_row, self.to_col))
    }

    pub(crate) fn cell(row: u32, col: u32) -> Self {
        Area {
            row,
            col,
            to_row: row,
            to_col: col,
        }
    }

    /// Both together, when they meet and `other` is not inside.
    #[cfg(feature = "wasm")]
    pub(crate) fn with(self, other: CellRange) -> Option<Self> {
        let other = Area {
            row: other.start.row,
            col: other.start.col,
            to_row: other.end.row,
            to_col: other.end.col,
        };
        let both = Area {
            row: self.row.min(other.row),
            col: self.col.min(other.col),
            to_row: self.to_row.max(other.to_row),
            to_col: self.to_col.max(other.to_col),
        };
        (self.meets(other) && both != self).then_some(both)
    }

    fn meets(self, other: Area) -> bool {
        self.row <= other.to_row
            && other.row <= self.to_row
            && self.col <= other.to_col
            && other.col <= self.to_col
    }

    fn after(self, lines: Lines) -> Option<Self> {
        let (from, to) = match lines.axis {
            Axis::Rows => (self.row, self.to_row),
            Axis::Cols => (self.col, self.to_col),
        };
        let (from, to) = lines.span(from, to)?;
        Some(match lines.axis {
            Axis::Rows => Area {
                row: from,
                to_row: to,
                ..self
            },
            Axis::Cols => Area {
                col: from,
                to_col: to,
                ..self
            },
        })
    }
}

pub(crate) fn cell(row: u32, col: u32) -> CellRef {
    CellRef {
        row,
        col,
        abs_row: false,
        abs_col: false,
    }
}

/// Rows or columns that came or went, without the sheet they are in.
#[derive(Clone, Copy)]
struct Lines {
    axis: Axis,
    at: u32,
    count: u32,
    insert: bool,
}

impl Lines {
    fn end(self) -> u32 {
        self.at.saturating_add(self.count)
    }

    /// Where a line is after this; none when it went.
    fn line(self, line: u32) -> Option<u32> {
        if line < self.at {
            Some(line)
        } else if self.insert {
            Some(line.saturating_add(self.count))
        } else {
            (line >= self.end()).then(|| line - self.count)
        }
    }

    /// The lines from the first to the last after this: wider by what came between them, shorter by what went.
    fn span(self, from: u32, to: u32) -> Option<(u32, u32)> {
        if self.insert {
            return Some((self.line(from)?, self.line(to)?));
        }
        let gone_before = |line: u32| line.clamp(self.at, self.end()) - self.at;
        let from = from - gone_before(from);
        let end = to.saturating_add(1) - gone_before(to.saturating_add(1));
        (end > from).then(|| (from, end - 1))
    }
}

impl Edit {
    /// This edit as it must read once `first` has happened, both made on a workbook with the sheets `names`. None when
    /// `first` took its place away.
    pub(crate) fn after(&self, first: &Edit, names: &[String]) -> Option<Edit> {
        let mut edit = self.clone();
        match *first {
            Edit::Lines {
                sheet,
                axis,
                at,
                count,
                insert,
            } => {
                let lines = Lines {
                    axis,
                    at,
                    count,
                    insert,
                };
                if edit.sheet() == Some(sheet) {
                    edit = edit.after_lines(lines)?;
                }
                edit.rewrite_formulas(first, names)?;
            }
            Edit::RenameSheet { .. } => edit.rewrite_formulas(first, names)?,
            Edit::AddSheet { index, .. } => {
                let place = edit.sheet_mut();
                *place += u32::from(*place >= index);
            }
            Edit::RemoveSheet { index } => {
                let adds = matches!(edit, Edit::AddSheet { .. });
                let place = edit.sheet_mut();
                if *place == index && !adds {
                    return None;
                }
                *place -= u32::from(*place > index);
            }
            _ => {}
        }
        Some(edit)
    }

    /// What this edit does to places once `first` has happened, for one that has been taken already: lines it deletes
    /// around new ones are two groups then.
    pub(crate) fn around(&self, first: &Edit, names: &[String]) -> Vec<Edit> {
        if let (
            &Edit::Lines {
                sheet,
                axis,
                at,
                count,
                insert: false,
            },
            &Edit::Lines {
                sheet: other,
                axis: along,
                at: new,
                count: more,
                insert: true,
            },
        ) = (self, first)
            && (sheet, axis) == (other, along)
            && (at + 1..at.saturating_add(count)).contains(&new)
        {
            let part = |at, count| Edit::Lines {
                sheet,
                axis,
                at,
                count,
                insert: false,
            };
            return vec![part(new + more, at + count - new), part(at, new - at)];
        }
        self.after(first, names).into_iter().collect()
    }

    /// The edit that takes the places this one made away again, or gives back those it took. None when it moves nothing.
    pub(crate) fn back(&self, names: &[String]) -> Option<Edit> {
        match self {
            Edit::Lines {
                sheet,
                axis,
                at,
                count,
                insert,
            } => Some(Edit::Lines {
                sheet: *sheet,
                axis: *axis,
                at: *at,
                count: *count,
                insert: !insert,
            }),
            Edit::AddSheet { index, .. } => Some(Edit::RemoveSheet { index: *index }),
            Edit::RemoveSheet { index } => Some(Edit::AddSheet {
                index: *index,
                name: names.get(*index as usize)?.clone(),
            }),
            Edit::RenameSheet { sheet, .. } => Some(Edit::RenameSheet {
                sheet: *sheet,
                name: names.get(*sheet as usize)?.clone(),
            }),
            _ => None,
        }
    }

    /// Whether other edits have to be read anew after this one.
    pub(crate) fn moves(&self) -> bool {
        matches!(
            self,
            Edit::Lines { .. }
                | Edit::AddSheet { .. }
                | Edit::RemoveSheet { .. }
                | Edit::RenameSheet { .. }
        )
    }

    /// Whether both set the same thing, so that taking the first one back would not show, or would undo the second.
    pub(crate) fn meets(&self, later: &Edit) -> bool {
        if self.sheet() != later.sheet() {
            return false;
        }
        match (self, later) {
            (Edit::RenameSheet { .. }, Edit::RenameSheet { .. }) => true,
            (
                Edit::Size { axis, at, .. },
                Edit::Size {
                    axis: other,
                    at: there,
                    ..
                },
            ) => axis == other && at == there,
            // What was typed and how it looks are two things.
            (Edit::Cells { .. }, Edit::Style { .. }) | (Edit::Style { .. }, Edit::Cells { .. }) => {
                false
            }
            _ => {
                let theirs = later.areas();
                self.areas()
                    .iter()
                    .any(|area| theirs.iter().any(|other| area.meets(*other)))
            }
        }
    }

    fn areas(&self) -> Vec<Area> {
        match self {
            Edit::Cells { cells, .. } => {
                cells.iter().map(|at| Area::cell(at.row, at.col)).collect()
            }
            Edit::Style { area, .. } | Edit::Format { area, .. } | Edit::Merge { area, .. } => {
                vec![*area]
            }
            _ => Vec::new(),
        }
    }

    fn sheet(&self) -> Option<u32> {
        match self {
            Edit::AddSheet { .. } | Edit::RemoveSheet { .. } => None,
            Edit::Cells { sheet, .. }
            | Edit::Lines { sheet, .. }
            | Edit::Size { sheet, .. }
            | Edit::Style { sheet, .. }
            | Edit::Format { sheet, .. }
            | Edit::Merge { sheet, .. }
            | Edit::RenameSheet { sheet, .. } => Some(*sheet),
        }
    }

    fn sheet_mut(&mut self) -> &mut u32 {
        match self {
            Edit::Cells { sheet, .. }
            | Edit::Lines { sheet, .. }
            | Edit::Size { sheet, .. }
            | Edit::Style { sheet, .. }
            | Edit::Format { sheet, .. }
            | Edit::Merge { sheet, .. }
            | Edit::RenameSheet { sheet, .. }
            | Edit::AddSheet { index: sheet, .. }
            | Edit::RemoveSheet { index: sheet } => sheet,
        }
    }

    fn after_lines(self, lines: Lines) -> Option<Edit> {
        Some(match self {
            Edit::Cells { sheet, cells } => {
                let cells: Vec<Typed> = cells
                    .into_iter()
                    .filter_map(|typed| {
                        let area = Area::cell(typed.row, typed.col).after(lines)?;
                        Some(Typed {
                            row: area.row,
                            col: area.col,
                            ..typed
                        })
                    })
                    .collect();
                if cells.is_empty() {
                    return None;
                }
                Edit::Cells { sheet, cells }
            }
            Edit::Style { sheet, area, patch } => Edit::Style {
                sheet,
                area: area.after(lines)?,
                patch,
            },
            Edit::Format {
                sheet,
                area,
                format,
            } => Edit::Format {
                sheet,
                area: area.after(lines)?,
                format,
            },
            Edit::Merge {
                sheet,
                area,
                merged,
            } => Edit::Merge {
                sheet,
                area: area.after(lines)?,
                merged,
            },
            Edit::Size {
                sheet,
                axis,
                at,
                size,
            } if axis == lines.axis => Edit::Size {
                sheet,
                axis,
                at: lines.line(at)?,
                size,
            },
            Edit::Lines {
                sheet,
                axis,
                at,
                count,
                insert,
            } if axis == lines.axis => {
                let (at, count) = if insert {
                    // Into a gap when the lines around the place went.
                    (lines.line(at).unwrap_or(lines.at), count)
                } else {
                    let (from, to) = lines.span(at, at.saturating_add(count.checked_sub(1)?))?;
                    // Somebody put new lines in between: those are not this person's to delete.
                    if to - from >= count {
                        return None;
                    }
                    (from, to - from + 1)
                };
                Edit::Lines {
                    sheet,
                    axis,
                    at,
                    count,
                    insert,
                }
            }
            edit => edit,
        })
    }

    fn rewrite_formulas(&mut self, first: &Edit, names: &[String]) -> Option<()> {
        let Edit::Cells { sheet, cells } = self else {
            return Some(());
        };
        let op = first.op()?;
        for typed in cells {
            if let Some(formula) = typed.input.strip_prefix('=') {
                let formula = remap_proposal_formula(formula, SheetId(*sheet), names, &op)?;
                typed.input = format!("={formula}");
            }
        }
        Some(())
    }

    /// The engine's own operation for it. Typed cells have none: the engine reads those itself.
    pub(crate) fn op(&self) -> Option<Op> {
        Some(match self.clone() {
            Edit::Cells { .. } => return None,
            Edit::Lines {
                sheet,
                axis,
                at,
                count,
                insert,
            } => {
                let sheet = SheetId(sheet);
                match (axis, insert) {
                    (Axis::Rows, true) => Op::InsertRows { sheet, at, count },
                    (Axis::Rows, false) => Op::DeleteRows { sheet, at, count },
                    (Axis::Cols, true) => Op::InsertCols { sheet, at, count },
                    (Axis::Cols, false) => Op::DeleteCols { sheet, at, count },
                }
            }
            Edit::Size {
                sheet,
                axis: Axis::Rows,
                at,
                size,
            } => Op::SetRowHeight {
                sheet: SheetId(sheet),
                row: at,
                height: size,
            },
            Edit::Size {
                sheet,
                axis: Axis::Cols,
                at,
                size,
            } => Op::SetColWidth {
                sheet: SheetId(sheet),
                col: at,
                width: size,
            },
            Edit::Style { sheet, area, patch } => Op::PatchRangeStyle {
                sheet: SheetId(sheet),
                range: area.range(),
                patch,
            },
            Edit::Format {
                sheet,
                area,
                format,
            } => Op::SetRangeNumberFormat {
                sheet: SheetId(sheet),
                range: area.range(),
                format,
            },
            Edit::Merge {
                sheet,
                area,
                merged: true,
            } => Op::MergeCells {
                sheet: SheetId(sheet),
                range: area.range(),
            },
            Edit::Merge { sheet, area, .. } => Op::UnmergeCells {
                sheet: SheetId(sheet),
                range: area.range(),
            },
            Edit::AddSheet { index, name } => Op::AddSheet {
                index: index as usize,
                name,
            },
            Edit::RemoveSheet { index } => Op::RemoveSheet {
                index: index as usize,
            },
            Edit::RenameSheet { sheet, name } => Op::RenameSheet {
                sheet: SheetId(sheet),
                name,
            },
        })
    }
}
