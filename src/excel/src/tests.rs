//! Several people on one workbook, with a server between them that is only a list of edits.

use std::collections::VecDeque;

use betteroffice_xlsx::{
    CellRange, CellValue, Sheet, SheetId, StylePatch, Workbook, WorkbookModel,
};

mod stays;
mod undo;

use crate::area::cell;
use crate::{Act, Area, Axis, Book, Copy, Edit, Entry, Followed, Refusal, Typed};

/// Two sheets, "One" and "Two"; in each A1 to C20 hold numbers and D1 a sum of them.
fn file() -> Vec<u8> {
    let model = WorkbookModel {
        sheets: ["One", "Two"].map(Sheet::new).into(),
        ..WorkbookModel::default()
    };
    let workbook = Workbook::from_model(model).expect("a workbook");
    let mut book = Book::open(&workbook.save().expect("a file"), 0).expect("a book");
    for sheet in 0..2 {
        let mut cells: Vec<Typed> = (0..60)
            .map(|n| typed(n / 3, n % 3, &n.to_string()))
            .collect();
        cells.push(typed(0, 3, "=SUM(A1:A20)+Two!B2"));
        book.apply(&Edit::Cells { sheet, cells }).expect("typed");
    }
    book.save().expect("a file")
}

fn typed(row: u32, col: u32, input: &str) -> Typed {
    Typed {
        row,
        col,
        input: input.into(),
        copied: false,
    }
}

fn types(row: u32, col: u32, input: &str) -> Edit {
    let cells = vec![typed(row, col, input)];
    Edit::Cells { sheet: 0, cells }
}

fn rows(at: u32, count: u32, insert: bool) -> Edit {
    Edit::Lines {
        sheet: 0,
        axis: Axis::Rows,
        at,
        count,
        insert,
    }
}

/// Everything a person sees of the workbook.
fn seen(book: &Book) -> String {
    let mut all = String::new();
    for (index, sheet) in (0..).zip(&book.workbook().model().sheets) {
        let range = CellRange::new(cell(0, 0), cell(50, 20));
        let cells = book.workbook().range_cells(SheetId(index), range);
        let mut merges: Vec<String> = sheet.merges.iter().map(|m| format!("{m:?}")).collect();
        merges.sort();
        all += &format!(
            "{} {:?} {:?} {merges:?} {cells:?}\n",
            sheet.name, sheet.col_widths, sheet.row_heights
        );
    }
    all
}

fn input(book: &Book, row: u32, col: u32) -> String {
    let at = cell(row, col);
    let cells = book
        .workbook()
        .range_cells(SheetId(0), CellRange::new(at, at));
    cells.expect("in the sheet")[0][0].input.clone()
}

enum Tell {
    Entry(Entry),
    Confirmed,
    Refused,
}

struct Room {
    server: Book,
    people: Vec<(Copy, VecDeque<Tell>)>,
    asked: VecDeque<(usize, u64, Entry)>,
    refusals: Vec<Refusal>,
    ids: u64,
}

impl Room {
    fn new(file: &[u8], people: usize) -> Room {
        let book = || Book::open(file, 0).expect("a book");
        Room {
            server: book(),
            people: (0..people)
                .map(|_| (Copy::new(book()), VecDeque::new()))
                .collect(),
            asked: VecDeque::new(),
            refusals: Vec::new(),
            ids: 0,
        }
    }

    fn id(&mut self) -> u64 {
        self.ids += 1;
        self.ids
    }

    fn edit(&mut self, person: usize, edit: Edit) -> Result<(), Refusal> {
        let id = self.id();
        self.people[person].0.edit(id, edit)
    }

    fn undo(&mut self, person: usize) -> bool {
        let id = self.id();
        self.people[person].0.undo(id)
    }

    fn redo(&mut self, person: usize) -> bool {
        let id = self.id();
        self.people[person].0.redo(id).is_ok_and(|done| done)
    }

    fn send(&mut self, person: usize) {
        if let Some((seen, entry)) = self.people[person].0.to_send() {
            self.asked.push_back((person, seen, entry.clone()));
        }
    }

    fn serve(&mut self) {
        let Some((author, seen, entry)) = self.asked.pop_front() else {
            return;
        };
        match self.server.propose(seen, entry) {
            Ok(entry) => {
                for (person, (_, told)) in self.people.iter_mut().enumerate() {
                    told.push_back(if person == author {
                        Tell::Confirmed
                    } else {
                        Tell::Entry(entry.clone())
                    });
                }
            }
            Err(refusal) => {
                self.refusals.push(refusal);
                self.people[author].1.push_back(Tell::Refused);
            }
        }
    }

    fn hear(&mut self, person: usize) {
        let (copy, told) = &mut self.people[person];
        let followed = match told.pop_front() {
            Some(Tell::Entry(entry)) => copy.follow(&entry),
            Some(Tell::Confirmed) => copy.confirmed(),
            Some(Tell::Refused) => copy.refused(),
            None => return,
        };
        assert_eq!(followed, Followed::Fine);
    }

    /// Until everybody has heard everything.
    fn settle(&mut self) {
        while !self.asked.is_empty()
            || self
                .people
                .iter()
                .any(|(copy, told)| !copy.settled() || !told.is_empty())
        {
            for person in 0..self.people.len() {
                self.send(person);
                self.serve();
                self.hear(person);
            }
        }
        let server = seen(&self.server);
        for (copy, _) in &self.people {
            assert_eq!(seen(copy.book()), server);
        }
    }
}

#[test]
fn a_value_typed_while_a_row_comes_in_above_lands_in_the_row_its_author_saw() {
    let mut room = Room::new(&file(), 2);
    room.edit(0, rows(2, 1, true)).expect("possible");
    room.edit(1, types(5, 0, "mine")).expect("possible");
    room.edit(1, types(6, 5, "=A6+Two!A6")).expect("possible");
    room.settle();
    assert_eq!(input(&room.server, 6, 0), "mine");
    assert_eq!(input(&room.server, 7, 5), "=A7+Two!A6");
}

#[test]
fn a_selection_stays_on_the_cells_its_person_sees() {
    let mut room = Room::new(&file(), 2);
    let area = Area {
        row: 4,
        col: 1,
        to_row: 6,
        to_col: 1,
    };
    let before = room.people[1].0.version();
    room.edit(0, rows(2, 3, true)).expect("possible");
    room.settle();
    let moved = Area {
        row: 7,
        to_row: 9,
        ..area
    };
    assert_eq!(room.people[1].0.moved(before, 0, area), Some((0, moved)));
    room.edit(0, rows(7, 3, false)).expect("possible");
    room.settle();
    let copy = &room.people[1].0;
    assert_eq!(copy.moved(before, 0, area), None);
    assert_eq!(copy.moved(copy.version(), 0, area), Some((0, area)));
    let late = types(20, 0, "=A21+A1");
    assert_eq!(copy.read_now(before, late.clone()), Some(late));
}

#[test]
fn the_time_in_formulas_is_the_one_the_workbook_was_opened_at() {
    let mut book = Book::open(&file(), 0).expect("a book");
    book.starts_at(0, 46_379.5);
    book.apply(&types(8, 5, "=TODAY()")).expect("possible");
    let value = book.workbook().model().sheets[0]
        .cell(cell(8, 5))
        .map(|cell| cell.value.clone());
    assert_eq!(value, Some(CellValue::Number { value: 46_379.0 }));
}

#[test]
fn results_the_file_lacks_are_worked_out_on_opening() {
    let mut book = Book::open(&file(), 0).expect("a book");
    book.apply(&types(8, 5, "=TODAY()")).expect("possible");
    let mut parts = ooxml_opc::unzip_parts(&book.save().expect("a file")).expect("a zip");
    let sheet = parts
        .iter_mut()
        .find(|part| part.0.ends_with("sheet1.xml"))
        .expect("a first sheet");
    let text = String::from_utf8(sheet.1.clone()).expect("text");
    let mut pieces = text.split("</f>");
    let mut without = pieces.next().expect("a formula").to_owned();
    for piece in pieces {
        let (_, rest) = piece.split_once("</v>").expect("a result");
        without += &format!("</f>{rest}");
    }
    sheet.1 = without.into_bytes();
    let mut book = Book::open(&ooxml_opc::rezip_parts(&parts).expect("a zip"), 0).expect("a book");
    book.starts_at(0, 46_379.5);
    let value = |row, col| {
        let sheet = &book.workbook().model().sheets[0];
        sheet.cell(cell(row, col)).map(|cell| cell.value.clone())
    };
    assert_eq!(value(0, 3), Some(CellValue::Number { value: 574.0 }));
    assert_eq!(value(8, 5), Some(CellValue::Number { value: 46_379.0 }));
}

#[test]
fn the_sheets_people_took_out_are_named_as_the_file_has_them() {
    let mut book = Book::open(&file(), 0).expect("a book");
    let edits = [
        Edit::RenameSheet {
            sheet: 1,
            name: "Other".into(),
        },
        Edit::AddSheet {
            index: 0,
            name: "New".into(),
        },
        Edit::RemoveSheet { index: 2 },
        Edit::RemoveSheet { index: 0 },
    ];
    for (id, edit) in (0..).zip(edits) {
        let act = Act::Edit(edit);
        book.take(&Entry { id, act }).expect("possible");
    }
    assert_eq!(book.removed(), ["Two"]);
}

#[test]
fn a_part_named_in_other_capitals_than_it_is_referred_by_is_read() {
    let mut parts = ooxml_opc::unzip_parts(&file()).expect("a zip");
    let sheet = parts.iter_mut().find(|part| part.0.ends_with("sheet2.xml"));
    let name = &mut sheet.expect("a second sheet").0;
    *name = name.replace("sheet2", "Sheet2");
    let renamed = ooxml_opc::rezip_parts(&parts).expect("a zip");
    let book = Book::open(&renamed, 0).expect("a book");
    assert_eq!(seen(&book), seen(&Book::open(&file(), 0).expect("a book")));
}

#[test]
fn edits_from_before_a_renewal_are_still_read_right() {
    let mut book = Book::open(&file(), 0).expect("a book");
    let entry = |id, edit| Entry {
        id,
        act: Act::Edit(edit),
    };
    book.take(&entry(1, rows(0, 1, true))).expect("possible");
    let saved = book.save().expect("a file");
    book.renew(&saved).expect("its own file");
    book.propose(0, entry(2, types(4, 0, "late")))
        .expect("taken");
    assert_eq!(input(&book, 5, 0), "late");
    let undo = Entry {
        id: 3,
        act: Act::Undo(0),
    };
    assert_eq!(book.propose(2, undo), Err(Refusal::TooLongAgo));
}

/// Numbers that are the same in every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u32::try_from(self.0 % u64::from(most)).expect("below a u32")
    }

    fn edit(&mut self, book: &Book) -> Edit {
        let names = book.names();
        let sheets = u32::try_from(names.len()).expect("few");
        let sheet = self.below(sheets);
        let (row, col) = (self.below(20), self.below(6));
        let axis = [Axis::Rows, Axis::Cols][self.below(2) as usize];
        let area = Area {
            row,
            col,
            to_row: row + self.below(3),
            to_col: col + 1 + self.below(3),
        };
        match self.below(16) {
            0..=5 => {
                let input = self.below(1 << 30).to_string();
                let cells = vec![typed(row, col, &input), typed(row + 1, col, "")];
                Edit::Cells { sheet, cells }
            }
            6..=7 => {
                let other = &names[self.below(sheets) as usize];
                let formula = format!("=SUM('{other}'!A{}:B{})+C3", row + 1, row + 4);
                let cells = vec![typed(row, col + 7, &formula)];
                Edit::Cells { sheet, cells }
            }
            kind @ 8..=11 => Edit::Lines {
                sheet,
                axis,
                at: col,
                count: 1 + self.below(3),
                insert: kind < 10,
            },
            12 => Edit::Style {
                sheet,
                area,
                patch: StylePatch {
                    bold: Some(true),
                    ..StylePatch::default()
                },
            },
            13 => Edit::Merge {
                sheet,
                area,
                merged: self.below(3) > 0,
            },
            14 => Edit::RenameSheet {
                sheet,
                name: format!("Name {}", self.below(1 << 30)),
            },
            _ if self.below(3) == 0 => Edit::RemoveSheet { index: sheet },
            _ => Edit::AddSheet {
                index: self.below(sheets + 1),
                name: format!("Sheet {}", self.below(1 << 30)),
            },
        }
    }
}

#[test]
fn whatever_three_people_do_at_once_all_end_with_the_servers_workbook() {
    let file = file();
    let mut undos = 0;
    // The nightly run sets the variable (`scripts/ci/full-size-tests.sh`, owner decision D89).
    let full = std::env::var_os("SUNNYCLOUD_FULL_TESTS").is_some();
    for round in 1..=if full { 40 } else { 10 } {
        let mut dice = Dice(round * 104_729);
        let mut room = Room::new(&file, 3);
        for _ in 0..200 {
            let person = dice.below(3) as usize;
            match dice.below(9) {
                0 => {
                    let edit = dice.edit(room.people[person].0.book());
                    // What the engine cannot do at once is refused at once.
                    let _refused = room.edit(person, edit);
                }
                1 => {
                    let undone = room.undo(person);
                    undos += u32::from(undone);
                    room.redo(person);
                }
                2..=4 => room.send(person),
                5 | 6 => room.serve(),
                _ => room.hear(person),
            }
        }
        room.settle();
        let mut without = Book::open(&file, 0).expect("a book");
        for standing in &room.server.standing {
            without.apply(&standing.edit).expect("it was possible");
        }
        assert_eq!(seen(&without), seen(&room.server), "round {round}");
        let saved = room.server.save().expect("a file");
        let opened = Book::open(&saved, 0).expect("a book");
        assert_eq!(seen(&opened), seen(&room.server), "round {round}");
    }
    assert!(undos > 10, "{undos} undos");
}

#[test]
fn an_edit_sent_again_after_a_lost_connection_is_made_once() {
    // Arrange
    let mut room = Room::new(&file(), 2);
    room.edit(0, rows(0, 1, true)).expect("possible");
    room.send(0);
    let (_, seen, entry) = room.asked[0].clone();
    room.people[0].0.send_again();
    room.send(0);

    // Act: the first one arrives when its author has a new connection, and hears of it as of anybody's.
    let taken = room.server.propose(seen, entry).expect("possible");
    room.asked.pop_front();
    for (_, told) in &mut room.people {
        told.push_back(Tell::Entry(taken.clone()));
    }
    room.settle();

    // Assert
    assert_eq!(room.refusals, [Refusal::Nothing]);
    assert_eq!(input(&room.server, 5, 0), "12");
}
