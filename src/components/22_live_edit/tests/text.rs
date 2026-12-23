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
        room.edit(&ann.change(0, 0, "yyyyyyyy"), 8),
        Err(EditRefused::TooLarge)
    );
    assert_eq!(room.to_file(), b"safe");
    assert_eq!(room.edit(&after_a_gap, LIMIT), Err(EditRefused::Broken));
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
