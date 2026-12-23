//! The rules of a room, on a file that lives in memory and a clock the tests move.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use contracts::{LiveAsk, LiveCaller, LiveEnd, LiveTell, SaveTrouble};
use tokio::sync::mpsc;
use tokio::time::{advance, timeout};
use uuid::Uuid;
use yrs::updates::decoder::Decode;
use yrs::{Doc, Text, Transact, Update};

use super::{Idle, LiveLimits, Note, Room};
use crate::content::{self, Content, Kind, NotWritten};
use crate::ports::{Access, Found, JournalFailed, Kept, RoomFile, Stored, Whole};

#[derive(Default)]
struct Disk {
    revision: Uuid,
    content: Vec<u8>,
    /// Who saved what; `None` is the owner.
    saves: Vec<(Option<Uuid>, String)>,
    trouble: Option<SaveTrouble>,
    /// Saves that failed.
    tries: usize,
    journal: Option<Kept>,
    journal_fails: bool,
    /// Accounts that may only view, and accounts whose share ended.
    viewers: Vec<Uuid>,
    ended: Vec<Uuid>,
    /// Why the content cannot be written.
    not_written: Option<NotWritten>,
    /// Why no edit is taken.
    refuses: Option<String>,
}

#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Disk>>);

impl Memory {
    fn with(content: &str) -> Memory {
        let memory = Memory::default();
        memory.change_outside(content);
        memory
    }

    fn change_outside(&self, content: &str) {
        let mut disk = self.disk();
        (disk.revision, disk.content) = (Uuid::new_v4(), content.into());
    }

    fn disk(&self) -> std::sync::MutexGuard<'_, Disk> {
        self.0.lock().expect("not poisoned")
    }

    fn saves(&self) -> Vec<(Option<Uuid>, String)> {
        self.disk().saves.clone()
    }
}

#[async_trait]
impl RoomFile for Memory {
    async fn access(&self, caller: &LiveCaller) -> Result<Access, LiveEnd> {
        let disk = self.disk();
        if disk.ended.contains(&caller.account) {
            return Err(LiveEnd::NotFound);
        }
        Ok(Access {
            owner: Uuid::nil(),
            may_edit: !disk.viewers.contains(&caller.account),
            revision: disk.revision,
        })
    }

    async fn read(&self) -> Result<Found, LiveEnd> {
        let disk = self.disk();
        Ok(Found {
            revision: disk.revision,
            kind: Kind::Text,
            content: disk.content.clone(),
        })
    }

    async fn open(&self, kind: Kind, content: Vec<u8>) -> Result<Box<dyn Content>, LiveEnd> {
        let now = sc_clock::Timestamp::from_unix_micros(0);
        let inner = content::open(kind, content, &LiveLimits::default(), None, now).await?;
        Ok(Box::new(Fragile(inner, self.clone())))
    }

    async fn restore(&self, form: u8, updates: &[Vec<u8>]) -> Result<Box<dyn Content>, LiveEnd> {
        let inner = content::restore(form, updates, &LiveLimits::default(), None).await?;
        Ok(Box::new(Fragile(inner, self.clone())))
    }

    async fn save(
        &self,
        by: Option<&LiveCaller>,
        base: Uuid,
        content: Vec<u8>,
    ) -> Result<Stored, SaveTrouble> {
        let mut disk = self.disk();
        if let Some(trouble) = disk.trouble {
            disk.tries += 1;
            return Err(trouble);
        }
        let copy = base != disk.revision;
        let text = String::from_utf8(content.clone()).expect("text");
        disk.saves.push((by.map(|by| by.account), text));
        (disk.revision, disk.content) = (Uuid::new_v4(), content);
        Ok(Stored {
            revision: disk.revision,
            copy,
        })
    }

    async fn kept(&self) -> Result<Option<Kept>, JournalFailed> {
        Ok(self.disk().journal.clone())
    }

    async fn keep_whole(&self, whole: Whole<'_>) -> Result<(), JournalFailed> {
        self.disk().journal = Some(Kept {
            room_id: whole.room_id,
            base: whole.base,
            form: whole.form,
            unsaved_by: whole.unsaved_by.cloned(),
            updates: vec![whole.state.to_vec()],
        });
        Ok(())
    }

    async fn keep_edits(&self, by: &LiveCaller, updates: &[Vec<u8>]) -> Result<(), JournalFailed> {
        let mut disk = self.disk();
        if disk.journal_fails {
            return Err(JournalFailed);
        }
        let journal = disk.journal.as_mut().expect("a room has a journal");
        journal.unsaved_by = Some(by.clone());
        journal.updates.extend_from_slice(updates);
        Ok(())
    }

    async fn forget(&self) -> Result<(), JournalFailed> {
        self.disk().journal = None;
        Ok(())
    }
}

/// A text that can fail to be written, as an office file can.
struct Fragile(Box<dyn Content>, Memory);

#[async_trait]
impl Content for Fragile {
    fn form(&self) -> u8 {
        self.0.form()
    }

    async fn edit(&mut self, update: Vec<u8>) -> Result<Vec<u8>, crate::text::EditRefused> {
        if let Some(why) = self.1.disk().refuses.clone() {
            return Err(crate::text::EditRefused::NotTaken(why));
        }
        self.0.edit(update).await
    }

    fn missing_from(&self, known: &[u8]) -> Result<Vec<u8>, crate::text::EditRefused> {
        self.0.missing_from(known)
    }

    async fn to_file(&mut self) -> Result<Vec<u8>, NotWritten> {
        let trouble = self.1.disk().not_written;
        match trouble {
            Some(trouble) => Err(trouble),
            None => self.0.to_file().await,
        }
    }
}

async fn start(memory: &Memory) -> mpsc::Sender<Note> {
    let (sender, notes) = mpsc::channel(256);
    let room = Room::open(memory.clone(), LiveLimits::default())
        .await
        .unwrap_or_else(|end| panic!("the room opens: {end:?}"));
    tokio::spawn(room.run(notes, Idle::default(), mpsc::Receiver::is_empty));
    sender
}

/// A person with a browser.
struct Guest {
    seat: Uuid,
    account: Uuid,
    room: mpsc::Sender<Note>,
    tells: mpsc::Receiver<LiveTell>,
    doc: Doc,
    room_id: Uuid,
    sent: u32,
}

impl Guest {
    async fn enter(memory: &Memory, room: &mpsc::Sender<Note>, name: &str) -> Guest {
        let mut guest = Guest::at_the_door(memory, room, name).await;
        let LiveTell::Hello { room_id, .. } = guest.next().await else {
            panic!("the first thing is Hello");
        };
        guest.room_id = room_id;
        let join = LiveAsk::Join {
            room_id: None,
            state_vector: Vec::new(),
        };
        guest.ask(join).await;
        let LiveTell::State(state) = guest.next().await else {
            panic!("a join is answered with the text");
        };
        guest.receive(&state);
        let journal = memory.disk().journal.clone().expect("a journal");
        if journal.unsaved_by.is_none() {
            assert!(!guest.saved().await, "told that nothing is unsaved");
        }
        guest
    }

    async fn at_the_door(memory: &Memory, room: &mpsc::Sender<Note>, name: &str) -> Guest {
        let caller = LiveCaller {
            account: Uuid::new_v4(),
            label: name.to_owned(),
            share: None,
        };
        let (sender, tells) = mpsc::channel(1024);
        let guest = Guest {
            seat: Uuid::new_v4(),
            account: caller.account,
            room: room.clone(),
            tells,
            doc: Doc::new(),
            room_id: Uuid::nil(),
            sent: 0,
        };
        let note = Note::Enter {
            seat: guest.seat,
            access: memory.access(&caller).await.expect("access"),
            name: name.to_owned(),
            caller,
            tells: sender,
        };
        assert!(room.send(note).await.is_ok());
        guest
    }

    fn receive(&self, update: &[u8]) {
        let update = Update::decode_v1(update).expect("an update");
        self.doc.transact_mut().apply_update(update).expect("fits");
    }

    async fn ask(&self, ask: LiveAsk) {
        let note = Note::Ask {
            seat: self.seat,
            ask,
        };
        assert!(self.room.send(note).await.is_ok());
    }

    /// Types at the start.
    async fn types(&mut self, words: &str) {
        let text = self.doc.get_or_insert_text("text");
        let update = {
            let mut txn = self.doc.transact_mut();
            text.insert(&mut txn, 0, words);
            txn.encode_update_v1()
        };
        self.sent += 1;
        let seq = self.sent;
        self.ask(LiveAsk::Edit { seq, update }).await;
    }

    async fn takes_back(&mut self, length: usize) {
        let text = self.doc.get_or_insert_text("text");
        let update = {
            let mut txn = self.doc.transact_mut();
            text.remove_range(&mut txn, 0, length as u32);
            txn.encode_update_v1()
        };
        self.sent += 1;
        let seq = self.sent;
        self.ask(LiveAsk::Edit { seq, update }).await;
    }

    async fn next(&mut self) -> LiveTell {
        timeout(Duration::from_secs(3600), self.tells.recv())
            .await
            .expect("something within an hour")
            .expect("the seat stands")
    }

    /// The next tell that `wanted` picks; the others are passed over.
    async fn until<T>(&mut self, wanted: impl Fn(&LiveTell) -> Option<T>) -> T {
        loop {
            if let Some(found) = wanted(&self.next().await) {
                return found;
            }
        }
    }

    async fn confirmed(&mut self) {
        let last = self.sent;
        self.until(|tell| (*tell == LiveTell::Confirmed(last)).then_some(()))
            .await;
    }

    async fn saved(&mut self) -> bool {
        self.until(|tell| match tell {
            LiveTell::Saved { copy, .. } => Some(*copy),
            _ => None,
        })
        .await
    }

    async fn leaves(self) {
        assert!(
            self.room
                .send(Note::Leave { seat: self.seat })
                .await
                .is_ok()
        );
    }
}

#[tokio::test(start_paused = true)]
async fn edits_of_two_people_reach_both_and_are_saved_once_after_a_pause() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    let mut bob = Guest::enter(&memory, &room, "Bob").await;
    let introduced = |tell: &LiveTell| match tell {
        LiveTell::Person { name, .. } => Some(name.clone()),
        _ => None,
    };
    assert_eq!(ann.until(introduced).await, "Bob");
    assert_eq!(bob.until(introduced).await, "Ann");

    // Act
    ann.types("a ").await;
    ann.confirmed().await;
    let change = |tell: &LiveTell| match tell {
        LiveTell::Changed(update) => Some(update.clone()),
        _ => None,
    };
    let from_ann = bob.until(change).await;
    bob.receive(&from_ann);
    bob.types("b ").await;

    // Assert
    assert!(!bob.saved().await && !ann.saved().await);
    assert_eq!(memory.saves(), [(Some(bob.account), "b a end".to_owned())]);
    advance(Duration::from_secs(300)).await;
    assert_eq!(memory.saves().len(), 1, "nothing new, nothing saved");
}

#[tokio::test(start_paused = true)]
async fn somebody_who_never_stops_typing_is_saved_within_a_minute() {
    // Arrange
    let memory = Memory::with("");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;

    // Act
    for _ in 0..70 {
        ann.types("x").await;
        ann.confirmed().await;
        advance(Duration::from_secs(1)).await;
    }

    // Assert
    assert_eq!(memory.saves().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn the_last_one_out_saves_at_once() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    ann.types("a ").await;
    ann.confirmed().await;

    // Act
    ann.leaves().await;
    tokio::time::sleep(Duration::from_millis(10)).await;

    // Assert
    assert_eq!(memory.saves().len(), 1);
    assert!(memory.disk().journal.is_some(), "the room lingers");
    tokio::time::sleep(Duration::from_secs(601)).await;
    assert!(memory.disk().journal.is_none() && room.is_closed());
}

#[tokio::test(start_paused = true)]
async fn a_viewer_sees_changes_and_makes_none() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    let mut eve = Guest::enter(&memory, &room, "Eve").await;
    memory.disk().viewers.push(eve.account);
    let rights = |tell: &LiveTell| (*tell == LiveTell::Rights { may_edit: false }).then_some(());
    eve.until(rights).await;

    // Act
    eve.types("no ").await;
    ann.types("yes ").await;

    // Assert
    eve.until(rights).await;
    eve.until(|tell| matches!(tell, LiveTell::Changed(_)).then_some(()))
        .await;
    ann.saved().await;
    assert_eq!(memory.saves(), [(Some(ann.account), "yes end".to_owned())]);
}

#[tokio::test(start_paused = true)]
async fn an_ended_share_ends_the_seat_and_the_edits_are_saved_by_somebody_else() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    let mut eve = Guest::enter(&memory, &room, "Eve").await;
    eve.types("eve ").await;
    eve.confirmed().await;

    // Act
    memory.disk().ended.push(eve.account);

    // Assert
    let ended = |tell: &LiveTell| match tell {
        LiveTell::End(end) => Some(*end),
        _ => None,
    };
    let at_most = Duration::from_secs(5);
    let end = timeout(at_most, eve.until(ended)).await;
    assert_eq!(end.expect("within 5 s"), LiveEnd::NotFound);
    ann.saved().await;
    assert_eq!(memory.saves(), [(Some(ann.account), "eve end".to_owned())]);
}

#[tokio::test(start_paused = true)]
async fn what_was_confirmed_survives_a_stop_of_the_server() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    ann.types("a ").await;
    ann.confirmed().await;
    let journal = memory.disk().journal.clone();

    // Act: a new process knows only what is stored.
    let after = Memory::with("end");
    let revision = memory.disk().revision;
    (after.disk().revision, after.disk().journal) = (revision, journal);
    let room = start(&after).await;
    let bob = Guest::enter(&after, &room, "Bob").await;

    // Assert: the same room, so Ann's browser can come back, and nobody has to for the save.
    assert_eq!(bob.room_id, ann.room_id);
    bob.leaves().await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    assert_eq!(after.saves(), [(Some(ann.account), "a end".to_owned())]);
}

#[tokio::test(start_paused = true)]
async fn an_edit_that_is_not_in_the_journal_is_told_to_nobody() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    let mut bob = Guest::enter(&memory, &room, "Bob").await;
    memory.disk().journal_fails = true;

    // Act
    ann.types("a ").await;

    // Assert
    for guest in [&mut ann, &mut bob] {
        let end = guest
            .until(|tell| match tell {
                LiveTell::Confirmed(_) | LiveTell::Changed(_) => Some(None),
                LiveTell::End(end) => Some(Some(*end)),
                _ => None,
            })
            .await;
        assert_eq!(end, Some(LiveEnd::Failed));
    }
}

#[tokio::test(start_paused = true)]
async fn a_save_that_failed_is_told_and_tried_again() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    memory.disk().trouble = Some(SaveTrouble::NoSpace);
    ann.types("a ").await;

    // Act
    ann.until(|tell| (*tell == LiveTell::SaveFailed(SaveTrouble::NoSpace)).then_some(()))
        .await;
    memory.disk().trouble = None;

    // Assert
    ann.saved().await;
    assert_eq!(memory.saves(), [(Some(ann.account), "a end".to_owned())]);
}

#[tokio::test(start_paused = true)]
async fn a_file_changed_outside_is_kept_beside_or_opened_anew() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    ann.types("a ").await;
    ann.confirmed().await;

    // Act and assert: with unsaved edits both contents are kept.
    memory.change_outside("other");
    assert!(ann.saved().await, "told that there is a copy");
    let first = ann.room_id;
    ann.leaves().await;

    // Without them the next person gets the new content, in a new room.
    memory.change_outside("newest");
    let mut bob = Guest::enter(&memory, &room, "Bob").await;
    assert_ne!(bob.room_id, first);
    bob.types("b ").await;
    assert!(!bob.saved().await);
    assert_eq!(memory.saves()[1].1, "b newest");
}

#[tokio::test(start_paused = true)]
async fn a_full_room_turns_people_away() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut inside = Vec::new();
    for _ in 0..LiveLimits::default().people {
        inside.push(Guest::enter(&memory, &room, "one").await);
    }

    // Act
    let mut late = Guest::at_the_door(&memory, &room, "late").await;

    // Assert
    assert_eq!(late.next().await, LiveTell::End(LiveEnd::Full));
}

#[tokio::test(start_paused = true)]
async fn a_save_that_the_journal_missed_makes_no_copy() {
    // Arrange: the server stopped after the save and before the journal knew of it.
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    ann.types("a ").await;
    ann.confirmed().await;
    let journal = memory.disk().journal.clone();
    ann.saved().await;

    // Act
    memory.disk().journal = journal;
    let _room = start(&memory).await;
    tokio::time::sleep(Duration::from_secs(1)).await;

    // Assert
    assert_eq!(memory.saves().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_long_journal_is_written_anew_and_keeps_what_is_not_saved() {
    // Arrange
    let memory = Memory::with("end");
    memory.disk().trouble = Some(SaveTrouble::NoSpace);
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    let much = "x".repeat(1 << 20);

    // Act: typed and taken back again, over and over.
    for _ in 0..20 {
        ann.types(&much).await;
        ann.takes_back(much.len()).await;
        ann.confirmed().await;
    }

    // Assert
    let kept = memory.disk().journal.clone().expect("a journal");
    let bytes: usize = kept.updates.iter().map(Vec::len).sum();
    assert!(bytes < 17 << 20, "{bytes}");
    assert_eq!(kept.unsaved_by.map(|by| by.account), Some(ann.account));
}

#[tokio::test(start_paused = true)]
async fn an_empty_room_that_cannot_save_waits_between_its_tries() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    memory.disk().trouble = Some(SaveTrouble::NoSpace);
    ann.types("a ").await;
    ann.confirmed().await;
    let author = ann.account;
    ann.leaves().await;

    // Act: long after an empty room would have ended.
    tokio::time::sleep(Duration::from_secs(1200)).await;
    let tries = memory.disk().tries;

    // Assert: with a clock that only moves when everything sleeps, a room that never sleeps would hang here.
    assert!((30..=41).contains(&tries), "{tries}");
    memory.disk().trouble = None;
    tokio::time::sleep(Duration::from_secs(31)).await;
    assert_eq!(memory.saves(), [(Some(author), "a end".to_owned())]);
}

#[tokio::test(start_paused = true)]
async fn an_edit_on_top_of_a_refused_one_ends_only_its_sender() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    let mut eve = Guest::enter(&memory, &room, "Eve").await;
    memory.disk().viewers.push(eve.account);
    let may_edit = |wanted: bool| {
        move |tell: &LiveTell| (*tell == LiveTell::Rights { may_edit: wanted }).then_some(())
    };
    eve.until(may_edit(false)).await;
    eve.types("refused ").await;
    eve.until(may_edit(false)).await;
    memory.disk().viewers.clear();
    eve.until(may_edit(true)).await;

    // Act
    eve.types("x").await;

    // Assert
    eve.until(|tell| (*tell == LiveTell::End(LiveEnd::Broken)).then_some(()))
        .await;
    ann.types("a ").await;
    ann.saved().await;
    assert_eq!(memory.saves(), [(Some(ann.account), "a end".to_owned())]);
}

#[tokio::test(start_paused = true)]
async fn an_empty_room_makes_room_for_others_and_one_in_use_does_not() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let ann = Guest::enter(&memory, &room, "Ann").await;

    // Act and assert
    assert!(room.send(Note::MakeRoom).await.is_ok());
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!room.is_closed());
    ann.leaves().await;
    assert!(room.send(Note::MakeRoom).await.is_ok());
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(room.is_closed() && memory.disk().journal.is_none());
}

#[tokio::test(start_paused = true)]
async fn a_save_that_would_lose_something_is_refused_and_no_edit_is_lost() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    memory.disk().not_written = Some(NotWritten::Loss);

    // Act
    ann.types("a ").await;
    ann.until(|tell| (*tell == LiveTell::SaveFailed(SaveTrouble::Loss)).then_some(()))
        .await;
    ann.leaves().await;
    tokio::time::sleep(Duration::from_secs(700)).await;

    // Assert: the file is as it was, and the next one to open it finds the edit, which is saved as soon as it can be.
    assert!(room.is_closed() && memory.saves().is_empty());
    assert_eq!(memory.disk().content, b"end");
    memory.disk().not_written = None;
    let room = start(&memory).await;
    let _bob = Guest::enter(&memory, &room, "Bob").await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(memory.saves()[0].1, "a end");
}

#[tokio::test(start_paused = true)]
async fn the_edit_after_a_refused_save_is_saved_without_the_long_wait() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    memory.disk().not_written = Some(NotWritten::Loss);
    ann.types("a ").await;
    ann.until(|tell| (*tell == LiveTell::SaveFailed(SaveTrouble::Loss)).then_some(()))
        .await;

    // Act
    memory.disk().not_written = None;
    ann.types("b ").await;
    tokio::time::sleep(Duration::from_secs(6)).await;

    // Assert
    assert_eq!(memory.saves().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_edit_that_is_not_taken_is_told_to_its_author_alone_and_leaves_no_trace() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    let mut bob = Guest::enter(&memory, &room, "Bob").await;
    let kept = memory.disk().journal.clone().expect("a journal").updates;
    memory.disk().refuses = Some("gone".into());

    // Act
    ann.types("lost ").await;

    // Assert
    let refused = LiveTell::Refused {
        seq: 1,
        why: "gone".into(),
    };
    ann.until(|tell| (*tell == refused).then_some(())).await;
    assert_eq!(
        memory.disk().journal.clone().expect("a journal").updates,
        kept
    );
    memory.disk().refuses = None;
    ann.doc = Doc::new();
    ann.types("a ").await;
    let refused_or_changed = |tell: &LiveTell| match tell {
        LiveTell::Refused { .. } => Some(false),
        LiveTell::Changed(_) => Some(true),
        _ => None,
    };
    assert!(bob.until(refused_or_changed).await);
}

#[tokio::test(start_paused = true)]
async fn a_dead_engine_ends_the_room_and_leaves_its_journal() {
    // Arrange
    let memory = Memory::with("end");
    let room = start(&memory).await;
    let mut ann = Guest::enter(&memory, &room, "Ann").await;
    memory.disk().not_written = Some(NotWritten::Broken);

    // Act
    ann.types("a ").await;

    // Assert
    ann.until(|tell| (*tell == LiveTell::End(LiveEnd::Failed)).then_some(()))
        .await;
    let kept = memory.disk().journal.clone().expect("a journal");
    assert_eq!(kept.unsaved_by.map(|by| by.account), Some(ann.account));
    assert!(memory.saves().is_empty());
}
