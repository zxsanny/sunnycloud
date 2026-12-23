//! Taking one's own edits back among those of others.

use super::{Room, file, input, rows, seen, types};
use crate::{Edit, Refusal};

#[test]
fn undo_takes_back_only_the_persons_own_last_edit() {
    let mut room = Room::new(&file(), 2);
    room.edit(0, types(4, 0, "first")).expect("possible");
    room.settle();
    room.edit(1, types(9, 1, "other")).expect("possible");
    room.edit(1, rows(0, 2, true)).expect("possible");
    room.settle();
    assert!(room.undo(0));
    room.settle();
    assert_eq!(input(&room.server, 6, 0), "12");
    assert_eq!(input(&room.server, 11, 1), "other");
    assert!(room.redo(0));
    room.settle();
    assert_eq!(input(&room.server, 6, 0), "first");
}

#[test]
fn undo_says_why_it_cannot() {
    let mut room = Room::new(&file(), 2);
    room.edit(0, types(4, 0, "first")).expect("possible");
    room.settle();
    room.edit(1, types(4, 0, "second")).expect("possible");
    room.settle();
    let before = seen(&room.server);
    assert!(room.undo(0));
    room.settle();
    assert_eq!(room.refusals, [Refusal::ChangedSince]);
    assert_eq!(seen(&room.server), before);
}

#[test]
fn undo_gives_back_the_content_of_deleted_rows_and_sheets() {
    for edit in [rows(3, 4, false), Edit::RemoveSheet { index: 1 }] {
        let mut room = Room::new(&file(), 2);
        let before = seen(&room.server);
        room.edit(0, edit).expect("possible");
        room.settle();
        assert_ne!(seen(&room.server), before);
        assert!(room.undo(0));
        room.settle();
        assert_eq!(seen(&room.server), before);
    }
}

#[test]
fn rows_somebody_has_typed_in_do_not_go_with_an_undo() {
    let mut room = Room::new(&file(), 2);
    room.edit(0, rows(3, 1, true)).expect("possible");
    room.settle();
    room.edit(1, types(3, 0, "inside")).expect("possible");
    room.settle();
    assert!(room.undo(0));
    room.settle();
    assert_eq!(room.refusals, [Refusal::ChangedSince]);
    assert_eq!(input(&room.server, 3, 0), "inside");
}

#[test]
fn a_row_put_into_a_block_that_goes_stays() {
    let mut room = Room::new(&file(), 2);
    room.edit(0, rows(2, 4, false)).expect("possible");
    room.edit(1, rows(4, 1, true)).expect("possible");
    room.edit(1, types(4, 0, "new")).expect("possible");
    room.settle();
    assert_eq!(input(&room.server, 2, 0), "new");
    assert_eq!(input(&room.server, 3, 0), "18");
}

#[test]
fn a_name_somebody_else_has_set_again_does_not_go_with_an_undo() {
    // Arrange
    let mut room = Room::new(&file(), 2);
    let name = |name: &str| Edit::RenameSheet {
        sheet: 1,
        name: name.into(),
    };
    room.edit(0, name("Mine")).expect("possible");
    room.settle();
    room.edit(1, name("Theirs")).expect("possible");
    room.settle();
    room.edit(1, types(2, 5, "=Theirs!A3")).expect("possible");
    room.settle();

    // Act
    assert!(room.undo(0));
    room.settle();

    // Assert
    assert_eq!(room.refusals, [Refusal::ChangedSince]);
    assert_eq!(input(&room.server, 2, 5), "=Theirs!A3");
}

#[test]
fn a_refused_undo_does_not_stand_before_the_edits_made_earlier() {
    // Arrange
    let mut room = Room::new(&file(), 2);
    room.edit(0, types(4, 0, "first")).expect("possible");
    room.edit(0, types(5, 0, "second")).expect("possible");
    room.settle();
    room.edit(1, types(5, 0, "theirs")).expect("possible");
    room.settle();

    // Act
    for _ in 0..2 {
        assert!(room.undo(0));
        room.settle();
    }

    // Assert
    assert_eq!(input(&room.server, 4, 0), "12");
    assert_eq!(input(&room.server, 5, 0), "theirs");
}
