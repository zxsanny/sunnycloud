//! What a shared text promises: everybody ends with the same text, and the file keeps its form.

use sunnycloud_live_edit::{EditRefused, NotText, SharedText};
use yrs::updates::decoder::Decode;
use yrs::{Doc, GetString, ReadTxn, StateVector, Text, Transact, Update};

const LIMIT: usize = 4 << 20;

/// A browser: its own copy, and the update of each thing it does.
struct Browser(Doc);

impl Browser {
    fn join(id: u64, room: &SharedText) -> Browser {
        let doc = Doc::with_client_id(id);
        doc.get_or_insert_text("text");
        let browser = Browser(doc);
        browser.receive(&room.missing_from(&[]).expect("the whole state"));
        browser
    }

    fn receive(&self, update: &[u8]) {
        let update = Update::decode_v1(update).expect("an update");
        self.0.transact_mut().apply_update(update).expect("applies");
    }

    fn change(&self, at: u32, delete: u32, insert: &str) -> Vec<u8> {
        let text = self.0.get_or_insert_text("text");
        let mut txn = self.0.transact_mut();
        text.remove_range(&mut txn, at, delete);
        text.insert(&mut txn, at, insert);
        txn.encode_update_v1()
    }

    fn text(&self) -> String {
        let text = self.0.get_or_insert_text("text");
        text.get_string(&self.0.transact())
    }
}

#[test]
fn two_people_at_the_same_place_both_keep_their_words() {
    // Arrange
    let room = SharedText::open(b"start end").expect("text");
    let (ann, bob) = (Browser::join(11, &room), Browser::join(22, &room));

    // Act
    let from_ann = ann.change(6, 0, "ann ");
    let from_bob = bob.change(6, 0, "bob ");
    room.edit(&from_bob, LIMIT).expect("merges");
    room.edit(&from_ann, LIMIT).expect("merges");
    ann.receive(&from_bob);
    bob.receive(&from_ann);

    // Assert
    let saved = String::from_utf8(room.to_file()).expect("text");
    assert!(saved.contains("ann ") && saved.contains("bob "), "{saved}");
    assert!(
        saved.starts_with("start ") && saved.ends_with("end"),
        "{saved}"
    );
    assert_eq!((ann.text(), bob.text()), (saved.clone(), saved));
}

#[test]
fn the_file_keeps_its_line_endings_and_byte_order_mark() {
    for (file, typed, expected) in [
        (
            "\u{feff}a\r\nb\r\n",
            "x\n",
            "\u{feff}x\na\r\nb\r\n".replace("x\n", "x\r\n"),
        ),
        ("a\nb", "x\n", "x\na\nb".to_owned()),
        ("", "x\n", "x\n".to_owned()),
    ] {
        // Arrange
        let room = SharedText::open(file.as_bytes()).expect("text");
        assert_eq!(room.to_file(), file.as_bytes(), "unedited");
        let ann = Browser::join(11, &room);

        // Act
        room.edit(&ann.change(0, 0, typed), LIMIT).expect("merges");

        // Assert
        assert_eq!(String::from_utf8(room.to_file()).expect("text"), expected);
    }
}

#[test]
fn letters_outside_ascii_and_emoji_are_not_cut() {
    // Arrange
    let room = SharedText::open("Привіт 👋 світ".as_bytes()).expect("text");
    let (ann, bob) = (Browser::join(11, &room), Browser::join(22, &room));

    // Act
    for update in [ann.change(0, 0, "👩‍👩‍👧 "), bob.change(0, 0, "їжак ")] {
        room.edit(&update, LIMIT).expect("merges");
    }

    // Assert
    let saved = String::from_utf8(room.to_file()).expect("text");
    assert!(saved.contains("👩‍👩‍👧 ") && saved.contains("їжак "), "{saved}");
    assert!(saved.ends_with("Привіт 👋 світ"), "{saved}");
}

#[test]
fn a_rebuilt_room_is_the_same_room() {
    // Arrange
    let file = b"one\r\ntwo\r\n";
    let room = SharedText::open(file).expect("text");
    let ann = Browser::join(11, &room);
    let start = room.missing_from(&[]).expect("state");
    let edits = [ann.change(0, 3, "ONE"), ann.change(4, 0, "and ")];
    for edit in &edits {
        room.edit(edit, LIMIT).expect("merges");
    }

    // Act
    let journal = std::iter::once(&start).chain(&edits).map(Vec::as_slice);
    let rebuilt = SharedText::restore(room.form(), journal).expect("rebuilt");

    // Assert: the same file, and a browser that was in the room before goes on without a second copy of the text.
    assert_eq!(rebuilt.to_file(), room.to_file());
    let missing = rebuilt
        .missing_from(&ann.0.transact().state_vector().encode())
        .expect("state");
    ann.receive(&missing);
    rebuilt
        .edit(&ann.change(0, 0, "> "), LIMIT)
        .expect("merges");
    assert_eq!(rebuilt.to_file(), b"> ONE\r\nand two\r\n");
}

#[test]
fn what_is_not_text_does_not_open() {
    for file in [&b"\xff\xfeh\x00i\x00"[..], b"a\0b", b"caf\xe9"] {
        assert_eq!(SharedText::open(file).err(), Some(NotText));
    }
}

#[test]
fn a_bad_edit_changes_nothing() {
    // Arrange
    let room = SharedText::open(b"safe").expect("text");
    let ann = Browser::join(11, &room);
    let _lost = ann.change(0, 0, "never sent ");
    let after_a_gap = ann.change(0, 0, "x");

    // Act and assert
    for noise in [&b""[..], b"\x01", b"hello there", &[0xff; 64]] {
        assert_eq!(
            room.edit(noise, LIMIT),
            Err(EditRefused::Unreadable),
            "{noise:?}"
        );
    }
    assert_eq!(
        room.edit(&Browser::join(12, &room).change(0, 0, "yyyyyyyy"), 8),
        Err(EditRefused::TooLarge)
    );
    assert_eq!(room.edit(&after_a_gap, LIMIT), Err(EditRefused::Unreadable));
    assert_eq!(room.to_file(), b"safe");
    let bob = Browser::join(22, &room);
    room.edit(&bob.change(0, 0, "still "), LIMIT)
        .expect("the room goes on");
    assert_eq!(room.to_file(), b"still safe");
}

#[test]
fn an_edit_brings_text_and_nothing_else() {
    // Arrange: one author, one block at 0 in the root "text", and no deletions.
    let room = SharedText::open(b"").expect("text");
    let block = |kind: u8, root: &[u8], content: &[u8]| {
        let mut update = vec![1, 1, 11, 0, kind, 1, root.len() as u8];
        update.extend_from_slice(root);
        update.extend_from_slice(content);
        update.push(0);
        update
    };
    // A list in a list in a list, deep enough to use up the stack of whoever follows it down.
    let mut deep = vec![1];
    deep.extend([117, 1].repeat(1 << 20));
    deep.push(126);

    // Act and assert
    for (what, update) in [
        ("nested lists", block(8, b"text", &deep)),
        ("another text", block(4, b"more", b"\x01x")),
        ("a mark", block(6, b"text", b"\x01b\x04true")),
        ("a carriage return", block(4, b"text", b"\x01\r")),
        ("too many authors", vec![0xff, 0xff, 0xff, 0xff, 0x0f]),
    ] {
        assert_eq!(
            room.edit(&update, LIMIT),
            Err(EditRefused::Unreadable),
            "{what}"
        );
    }
    assert!(room.missing_from(&[0xff, 0xff, 0xff, 0xff, 0x0f]).is_err());
    room.edit(&block(4, b"text", b"\x01x"), LIMIT)
        .expect("text");
    assert_eq!(room.to_file(), b"x");
}

#[test]
fn an_edit_that_is_merged_already_passes_in_a_full_file() {
    // Arrange
    let room = SharedText::open(b"").expect("text");
    let edit = Browser::join(11, &room).change(0, 0, "12345678");
    room.edit(&edit, 40).expect("merges");
    let full = room.to_file().len();

    // Act and assert
    room.edit(&edit, full).expect("sent again");
    assert_eq!(room.to_file(), b"12345678");
}

#[test]
fn every_kind_of_line_break_is_one_line_break() {
    // Arrange
    let room = SharedText::open(b"a\r\r\nb\rc\nd").expect("text");

    // Act
    let ann = Browser::join(11, &room);

    // Assert: the browser counts the same.
    assert_eq!(ann.text(), "a\n\nb\nc\nd");
}

#[test]
fn a_text_never_outgrows_the_file_limit_and_can_always_shrink() {
    for file in ["0123456789", "0\r\n1\r\n2\r\n3\r\n4"] {
        // Arrange
        let limit = 200;
        let room = SharedText::open(file.as_bytes()).expect("text");
        let ann = Browser::join(11, &room);

        // Act
        let refused = (0..200).find_map(|_| room.edit(&ann.change(0, 0, "\n"), limit).err());

        // Assert
        assert_eq!(refused, Some(EditRefused::TooLarge));
        assert!(room.to_file().len() <= limit);
        let full = room.to_file().len();
        let bob = Browser::join(22, &room);
        room.edit(&bob.change(0, 3, ""), full).expect("shrinks");
        assert!(room.to_file().len() < full);
    }
}

trait Encoded {
    fn encode(&self) -> Vec<u8>;
}

impl Encoded for StateVector {
    fn encode(&self) -> Vec<u8> {
        yrs::updates::encoder::Encode::encode_v1(self)
    }
}
