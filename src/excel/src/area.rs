//! Cells of a sheet, and where they are once rows or columns have come or gone.

use betteroffice_xlsx::{CellRange, CellRef};
use serde::{Deserialize, Serialize};

use crate::edit::Axis;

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

    pub(crate) fn meets(self, other: Area) -> bool {
        self.row <= other.to_row
            && other.row <= self.to_row
            && self.col <= other.to_col
            && other.col <= self.to_col
    }

    pub(crate) fn after(self, lines: Lines) -> Option<Self> {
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
pub(crate) struct Lines {
    pub axis: Axis,
    pub at: u32,
    pub count: u32,
    pub insert: bool,
}

impl Lines {
    fn end(self) -> u32 {
        self.at.saturating_add(self.count)
    }

    /// Where a line is after this; none when it went.
    pub(crate) fn line(self, line: u32) -> Option<u32> {
        if line < self.at {
            Some(line)
        } else if self.insert {
            Some(line.saturating_add(self.count))
        } else {
            (line >= self.end()).then(|| line - self.count)
        }
    }

    /// The lines from the first to the last after this: wider by what came between them, shorter by what went.
    pub(crate) fn span(self, from: u32, to: u32) -> Option<(u32, u32)> {
        if self.insert {
            return Some((self.line(from)?, self.line(to)?));
        }
        let gone_before = |line: u32| line.clamp(self.at, self.end()) - self.at;
        let from = from - gone_before(from);
        let end = to.saturating_add(1) - gone_before(to.saturating_add(1));
        (end > from).then(|| (from, end - 1))
    }
}
