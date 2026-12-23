//! What is refused because the engine would leave something behind, or make a file others do not take.

use betteroffice_xlsx::{CellRange, Sheet, WorkbookModel};

use super::{file, rows, typed, types};
use crate::area::cell;
use crate::stays::Opened;
use crate::{Area, Axis, Book, Edit, Refusal};

/// [`file`] with this XML after the cells of the sheet "One", and "Two" hidden or not.
fn file_with(xml: &str, two_is_hidden: bool) -> Vec<u8> {
    let mut parts = ooxml_opc::unzip_parts(&file()).expect("a zip");
    for (name, bytes) in &mut parts {
        let text = String::from_utf8_lossy(bytes).into_owned();
        if name.ends_with("sheet1.xml") {
            *bytes = text
                .replace("</sheetData>", &format!("</sheetData>{xml}"))
                .into();
        } else if name == "xl/workbook.xml" && two_is_hidden {
            *bytes = text
                .replace("name=\"Two\"", "name=\"Two\" state=\"hidden\"")
                .into();
        }
    }
    ooxml_opc::rezip_parts(&parts).expect("a zip")
}

fn refuses(file: &[u8], edit: &Edit) -> bool {
    let mut book = Book::open(file, 0).expect("a book");
    matches!(book.apply(edit), Err(Refusal::NotPossible(_)))
}

fn lines(sheet: u32, axis: Axis, at: u32) -> Edit {
    Edit::Lines {
        sheet,
        axis,
        at,
        count: 1,
        insert: true,
    }
}

const FORMATS: &str = r#"<conditionalFormatting sqref="A1:A1048576 D3:D4"><cfRule type="expression" priority="1">
    <formula>AND(D3&gt;1,Two!$C$9&lt;2)</formula></cfRule></conditionalFormatting>"#;

#[test]
fn rows_do_not_go_in_or_out_where_a_format_would_stay_behind() {
    let file = file_with(FORMATS, false);

    assert!(refuses(&file, &lines(0, Axis::Rows, 3)));
    assert!(!refuses(&file, &lines(0, Axis::Rows, 4)));
    assert!(refuses(&file, &lines(0, Axis::Cols, 0)));
    // What its formula is about.
    assert!(refuses(&file, &lines(1, Axis::Rows, 8)));
    assert!(!refuses(&file, &lines(1, Axis::Rows, 9)));
}

#[test]
fn rows_do_not_go_in_or_out_where_sparklines_would_stay_behind() {
    let main = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
    let file = file_with(
        &format!(
            r#"<extLst><ext xmlns:x14="{main}" uri="{{05C60535-1F16-4fd2-B633-F4F36F0B64E0}}">
            <x14:sparklineGroups xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main"><x14:sparklineGroup>
            <x14:sparklines><x14:sparkline><xm:f>Two!A2:A9</xm:f><xm:sqref>F2</xm:sqref></x14:sparkline></x14:sparklines>
            </x14:sparklineGroup></x14:sparklineGroups></ext></extLst>"#
        ),
        false,
    );

    assert!(refuses(&file, &lines(0, Axis::Rows, 1)));
    assert!(!refuses(&file, &lines(0, Axis::Rows, 2)));
    assert!(refuses(&file, &lines(1, Axis::Rows, 8)));
    assert!(!refuses(&file, &lines(1, Axis::Rows, 9)));
}

#[test]
fn a_format_is_found_on_its_sheet_when_sheets_have_moved() {
    // Arrange
    let mut book = Book::open(&file_with(FORMATS, false), 0).expect("a book");
    let new = |index, name: &str| Edit::AddSheet {
        index,
        name: name.into(),
    };

    // Act
    book.apply(&new(0, "New")).expect("possible");
    let free = book.apply(&lines(0, Axis::Rows, 0));
    let formatted = book.apply(&lines(1, Axis::Rows, 0));
    book.apply(&Edit::RemoveSheet { index: 1 })
        .expect("possible");
    let alone = book.apply(&lines(1, Axis::Rows, 0));

    // Assert
    assert_ne!(free.map_err(|_| ()), Err(()));
    assert!(formatted.is_err());
    assert_ne!(alone.map_err(|_| ()), Err(()));
}

#[test]
fn a_table_keeps_its_rows_and_is_not_merged() {
    // Arrange
    let table = r#"{"name":"Prices","sheet":0,"range":{"start":{"row":4,"col":1},"end":{"row":8,"col":2}},
        "header_rows":1,"totals_rows":0,"columns":["What","How much"]}"#;
    let model = WorkbookModel {
        sheets: vec![Sheet::new("One")],
        tables: vec![serde_json::from_str(table).expect("a table")],
        ..WorkbookModel::default()
    };
    let refused = |edit| Opened::default().why_not(&model, &[None], &edit).is_some();
    let merges = |row| Edit::Merge {
        sheet: 0,
        area: Area {
            row,
            col: 0,
            to_row: row + 1,
            to_col: 1,
        },
        merged: true,
    };

    // Act and assert
    assert!(refused(lines(0, Axis::Rows, 0)));
    assert!(refused(lines(0, Axis::Rows, 8)));
    assert!(!refused(lines(0, Axis::Rows, 9)));
    assert!(refused(lines(0, Axis::Cols, 2)));
    assert!(!refused(lines(0, Axis::Cols, 3)));
    assert!(refused(merges(8)));
    assert!(!refused(merges(9)));
}

#[test]
fn an_array_formula_is_changed_as_a_whole() {
    // Arrange
    let mut one = Sheet::new("One");
    one.set_array_formula(cell(2, 4), CellRange::new(cell(2, 4), cell(4, 4)));
    let model = WorkbookModel {
        sheets: vec![one],
        ..WorkbookModel::default()
    };
    let refused = |edit| Opened::default().why_not(&model, &[None], &edit).is_some();
    let whole = Edit::Cells {
        sheet: 0,
        cells: (2..5).map(|row| typed(row, 4, "")).collect(),
    };

    // Act and assert
    assert!(refused(types(3, 4, "1")));
    assert!(!refused(types(2, 4, "1")));
    assert!(!refused(whole));
    assert!(refused(rows(3, 1, true)));
    assert!(!refused(rows(2, 1, true)));
    assert!(refused(rows(1, 2, false)));
    assert!(!refused(rows(1, 4, false)));
}

#[test]
fn the_last_sheet_that_can_be_seen_stays() {
    let file = file_with("", true);
    let mut book = Book::open(&file, 0).expect("a book");
    let new = Edit::AddSheet {
        index: 0,
        name: "New".into(),
    };

    assert!(refuses(&file, &Edit::RemoveSheet { index: 0 }));
    book.apply(&new).expect("possible");
    assert_eq!(book.apply(&Edit::RemoveSheet { index: 1 }), Ok(true));
}
