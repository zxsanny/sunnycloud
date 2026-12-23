//! One open file. A single task owns the text, so edits have one order; it writes them to the journal before anybody
//! hears of them, and it is the only one that saves.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use contracts::{LiveAsk, LiveCaller, LiveEnd, LiveTell, SaveTrouble};
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use uuid::Uuid;

use crate::ports::{Access, Kept, RoomFile, Whole};
use crate::text::{EditRefused, SharedText};

/// Edits taken into one journal write.
const TOGETHER: usize = 64;

/// Bytes of edits after which the journal is written anew as one state, when no save has done it.
const LONG_JOURNAL: usize = 16 << 20;

/// Bytes of a room's journal that are never passed. The text has its own, smaller limit; this is for what stays of
/// everything that was typed and deleted again.
const MOST_KEPT: usize = 32 << 20;

/// Since when nobody is in a room and nothing is unsaved, for whoever looks for one to close.
pub(crate) type Idle = Arc<Mutex<Option<Instant>>>;

/// The numbers of `live_edit.md`; tests shorten them.
#[derive(Debug, Clone, Copy)]
pub struct LiveLimits {
    /// Bytes of a file that can be opened, and that an edit may make of it.
    pub file: usize,
    pub people: usize,
    pub rooms: usize,
    /// Without an edit for this long the text is saved.
    pub quiet: Duration,
    /// The longest an edit waits for its save.
    pub unsaved: Duration,
    pub retry: Duration,
    /// How long an empty room stays for people who lost their connection.
    pub linger: Duration,
    /// How often the rights of everybody in the room are read again.
    pub recheck: Duration,
}

impl Default for LiveLimits {
    fn default() -> Self {
        LiveLimits {
            file: 2 << 20,
            people: 20,
            rooms: 64,
            quiet: Duration::from_secs(5),
            unsaved: Duration::from_secs(60),
            retry: Duration::from_secs(30),
            linger: Duration::from_secs(600),
            recheck: Duration::from_secs(2),
        }
    }
}

pub(crate) enum Note {
    Enter {
        seat: Uuid,
        caller: LiveCaller,
        access: Access,
        name: String,
        tells: mpsc::Sender<LiveTell>,
    },
    Ask {
        seat: Uuid,
        ask: LiveAsk,
    },
    Leave {
        seat: Uuid,
    },
    /// Others need the place: a room that waits for nobody in particular ends.
    MakeRoom,
}

struct Person {
    number: u32,
    caller: LiveCaller,
    name: String,
    may_edit: bool,
    /// Has asked for the text; changes go to nobody else.
    joined: bool,
    cursor: Option<Arc<[u8]>>,
    tells: mpsc::Sender<LiveTell>,
}

/// Edits that are merged and not saved.
struct Unsaved {
    by: LiveCaller,
    since: Instant,
    last: Instant,
}

pub(crate) struct Room<F> {
    file: F,
    limits: LiveLimits,
    id: Uuid,
    text: SharedText,
    base: Uuid,
    people: HashMap<Uuid, Person>,
    numbers: u32,
    unsaved: Option<Unsaved>,
    /// Bytes of the journal's last whole state, and of the edits since.
    whole: usize,
    journal: usize,
    /// Not before this, after a save that failed.
    retry_at: Option<Instant>,
    /// The file is gone for good: only an edit or an asked save tries again.
    stuck: bool,
    empty_since: Instant,
    /// Somebody asked for the place.
    make_room: bool,
    recheck_at: Instant,
}

/// Whether the task goes on.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    On,
    /// The text in memory is not the one in the journal any more.
    Broken,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ended {
    /// Empty, saved, and its journal gone.
    Over,
    /// The journal has what the room had, and some of it may not be in the file yet.
    Broken,
}

impl<F: RoomFile> Room<F> {
    /// From the journal when there is one, else from the file.
    pub(crate) async fn open(file: F, limits: LiveLimits) -> Result<Self, LiveEnd> {
        let now = Instant::now();
        let kept = file.kept().await.map_err(|_| LiveEnd::Failed)?;
        let journal = kept
            .iter()
            .flat_map(|kept| &kept.updates)
            .map(Vec::len)
            .sum();
        let (id, base, text, unsaved) = match kept {
            Some(Kept {
                room_id,
                base,
                form,
                unsaved_by,
                updates,
            }) => {
                let text = SharedText::restore(form, updates.iter().map(Vec::as_slice))
                    .map_err(|_| LiveEnd::Failed)?;
                let mut unsaved = unsaved_by.map(|by| Unsaved {
                    by,
                    since: now,
                    last: now,
                });
                let mut base = base;
                // The server may have stopped after a save and before the journal knew of it: saved again, the file
                // would get a conflict copy of itself. A file that cannot be read now is saved as usual.
                if unsaved.is_some()
                    && let Ok((revision, content)) = file.read().await
                    && content == text.to_file()
                {
                    (base, unsaved) = (revision, None);
                }
                (room_id, base, text, unsaved)
            }
            None => {
                let (id, base, text) = fresh(&file, &limits).await?;
                (id, base, text, None)
            }
        };
        Ok(Room {
            file,
            limits,
            id,
            text,
            base,
            people: HashMap::new(),
            numbers: 0,
            unsaved,
            whole: 0,
            journal,
            retry_at: None,
            stuck: false,
            empty_since: now,
            make_room: false,
            recheck_at: now + limits.recheck,
        })
    }

    /// Runs until the room is empty and saved. `may_close` says whether nobody is on the way in, and then no one can
    /// come in any more.
    pub(crate) async fn run(
        mut self,
        mut notes: mpsc::Receiver<Note>,
        idle: Idle,
        may_close: impl Fn(&mpsc::Receiver<Note>) -> bool,
    ) -> Ended {
        loop {
            let waits = self.people.is_empty() && self.save_at().is_none();
            *idle.lock().unwrap_or_else(PoisonError::into_inner) =
                waits.then_some(self.empty_since);
            let step = tokio::select! {
                note = notes.recv() => match note {
                    Some(note) => self.take(note, &mut notes).await,
                    None => return Ended::Over,
                },
                () = sleep_until(self.next_look()) => self.look().await,
            };
            if step == Step::Broken {
                notes.close();
                self.end_all(LiveEnd::Failed);
                return Ended::Broken;
            }
            if self.is_over() {
                // Before the way in is closed: the next room must not find the journal half gone. Whoever comes in
                // now gets it written again.
                if self.file.forget().await.is_ok() && may_close(&notes) {
                    return Ended::Over;
                }
                if self.keep_whole().await == Step::Broken {
                    notes.close();
                    self.end_all(LiveEnd::Failed);
                    return Ended::Broken;
                }
                self.empty_since += self.limits.recheck;
                self.make_room = false;
            }
        }
    }

    fn is_over(&self) -> bool {
        self.people.is_empty()
            && (self.unsaved.is_none() || self.stuck)
            && (self.make_room || self.empty_since.elapsed() >= self.limits.linger)
    }

    fn save_at(&self) -> Option<Instant> {
        let unsaved = self.unsaved.as_ref().filter(|_| !self.stuck)?;
        let due = (unsaved.last + self.limits.quiet).min(unsaved.since + self.limits.unsaved);
        let due = if self.people.is_empty() {
            unsaved.last
        } else {
            due
        };
        Some(self.retry_at.map_or(due, |retry| due.max(retry)))
    }

    fn next_look(&self) -> Instant {
        match (self.save_at(), self.people.is_empty()) {
            // An empty room does not end before its save, however long that takes.
            (Some(save), true) => save,
            (None, true) => self.empty_since + self.limits.linger,
            (Some(save), false) => save.min(self.recheck_at),
            (None, false) => self.recheck_at,
        }
    }

    async fn look(&mut self) -> Step {
        let now = Instant::now();
        if !self.people.is_empty() && now >= self.recheck_at {
            self.recheck().await;
            self.recheck_at = Instant::now() + self.limits.recheck;
        }
        if self.save_at().is_some_and(|due| now >= due) {
            return self.save().await;
        }
        Step::On
    }

    async fn take(&mut self, note: Note, notes: &mut mpsc::Receiver<Note>) -> Step {
        let mut waiting = Some(note);
        while let Some(note) = waiting.take() {
            match note {
                Note::Enter {
                    seat,
                    caller,
                    access,
                    name,
                    tells,
                } => {
                    if self.enter(seat, caller, access, name, tells).await == Step::Broken {
                        return Step::Broken;
                    }
                }
                Note::Leave { seat } => self.leave(seat),
                Note::MakeRoom => self.make_room = self.people.is_empty(),
                Note::Ask { seat, ask } => match ask {
                    LiveAsk::Join {
                        room_id,
                        state_vector,
                    } => self.join(seat, room_id, &state_vector),
                    LiveAsk::Cursor(cursor) => self.cursor(seat, cursor.into()),
                    LiveAsk::Save => {
                        if self.unsaved.is_some() {
                            self.retry_at = None;
                            self.stuck = false;
                            return self.save().await;
                        }
                        self.tell(seat, self.is_saved());
                    }
                    LiveAsk::Edit { seq, update } => {
                        let (step, next) = self.edits(seat, seq, update, notes).await;
                        if step == Step::Broken {
                            return Step::Broken;
                        }
                        waiting = next;
                    }
                },
            }
        }
        Step::On
    }

    async fn enter(
        &mut self,
        seat: Uuid,
        caller: LiveCaller,
        access: Access,
        name: String,
        tells: mpsc::Sender<LiveTell>,
    ) -> Step {
        if self.people.len() >= self.limits.people {
            let _gone = tells.try_send(LiveTell::End(LiveEnd::Full));
            return Step::On;
        }
        let idle = self.people.is_empty() && self.unsaved.is_none();
        if idle && access.revision != self.base && self.changed_outside(&caller).await {
            match fresh(&self.file, &self.limits).await {
                Ok((id, base, text)) => (self.id, self.base, self.text) = (id, base, text),
                Err(end) => {
                    let _gone = tells.try_send(LiveTell::End(end));
                    return Step::On;
                }
            }
        }
        self.make_room = false;
        self.numbers += 1;
        let person = Person {
            number: self.numbers,
            caller,
            name,
            may_edit: access.may_edit,
            joined: false,
            cursor: None,
            tells,
        };
        let hello = LiveTell::Hello {
            person: person.number,
            may_edit: person.may_edit,
            room_id: self.id,
            bom: self.text.bom(),
            crlf: self.text.crlf(),
        };
        self.people.insert(seat, person);
        self.tell(seat, hello);
        Step::On
    }

    /// Reads the revision again: the one somebody brings along may be from before this room's own last save.
    async fn changed_outside(&self, caller: &LiveCaller) -> bool {
        matches!(self.file.access(caller).await, Ok(access) if access.revision != self.base)
    }

    fn join(&mut self, seat: Uuid, room_id: Option<Uuid>, state_vector: &[u8]) {
        let known = if room_id == Some(self.id) {
            state_vector
        } else {
            &[]
        };
        let state = match self.text.missing_from(known) {
            Ok(state) => state,
            Err(_) => return self.end(seat, LiveEnd::Broken),
        };
        let Some(person) = self.people.get_mut(&seat) else {
            return;
        };
        let first_time = !std::mem::replace(&mut person.joined, true);
        let own = introduction(person);
        self.tell(seat, LiveTell::State(state.into()));
        if self.unsaved.is_none() {
            self.tell(seat, self.is_saved());
        }
        if !first_time {
            return;
        }
        let mut others = Vec::new();
        for (_, other) in self
            .people
            .iter()
            .filter(|(id, p)| **id != seat && p.joined)
        {
            others.push(introduction(other));
            if let Some(cursor) = &other.cursor {
                others.push(LiveTell::CursorOf {
                    person: other.number,
                    cursor: Arc::clone(cursor),
                });
            }
        }
        for other in others {
            self.tell(seat, other);
        }
        self.tell_others(seat, &own);
    }

    fn is_saved(&self) -> LiveTell {
        LiveTell::Saved {
            revision_id: self.base,
            copy: false,
        }
    }

    fn cursor(&mut self, seat: Uuid, cursor: Arc<[u8]>) {
        let Some(person) = self.people.get_mut(&seat).filter(|person| person.joined) else {
            return;
        };
        person.cursor = Some(Arc::clone(&cursor));
        let tell = LiveTell::CursorOf {
            person: person.number,
            cursor,
        };
        self.tell_others(seat, &tell);
    }

    /// This edit and those already waiting behind it, in one journal write. Also gives back the first note that was
    /// not an edit.
    async fn edits(
        &mut self,
        seat: Uuid,
        seq: u32,
        update: Vec<u8>,
        notes: &mut mpsc::Receiver<Note>,
    ) -> (Step, Option<Note>) {
        let mut merged: Vec<(Uuid, u32)> = Vec::new();
        let mut updates: Vec<Vec<u8>> = Vec::new();
        let mut by = None;
        let mut waiting = Some((seat, seq, update));
        let mut other = None;
        while let Some((seat, seq, update)) = waiting.take() {
            match self.merge(seat, &update) {
                Ok(Some(caller)) => {
                    by = Some(caller);
                    merged.push((seat, seq));
                    updates.push(update);
                }
                Ok(None) => {}
                Err(()) => return (Step::Broken, None),
            }
            if updates.len() < TOGETHER {
                match notes.try_recv() {
                    Ok(Note::Ask {
                        seat,
                        ask: LiveAsk::Edit { seq, update },
                    }) => waiting = Some((seat, seq, update)),
                    Ok(note) => other = Some(note),
                    Err(_) => {}
                }
            }
        }
        let Some(by) = by else {
            return (Step::On, other);
        };
        if self.file.keep_edits(&by, &updates).await.is_err() {
            return (Step::Broken, None);
        }
        self.journal += updates.iter().map(Vec::len).sum::<usize>();
        let now = Instant::now();
        let since = self.unsaved.as_ref().map_or(now, |unsaved| unsaved.since);
        self.unsaved = Some(Unsaved {
            by,
            since,
            last: now,
        });
        self.stuck = false;
        if self.journal > LONG_JOURNAL && self.keep_whole().await == Step::Broken {
            return (Step::Broken, None);
        }
        for ((seat, seq), update) in merged.into_iter().zip(updates) {
            self.tell_others(seat, &LiveTell::Changed(update.into()));
            self.tell(seat, LiveTell::Confirmed(seq));
        }
        (Step::On, other)
    }

    /// `None` when the edit was refused and nothing changed; `Err` when the text broke.
    fn merge(&mut self, seat: Uuid, update: &[u8]) -> Result<Option<LiveCaller>, ()> {
        let Some(person) = self.people.get(&seat) else {
            return Ok(None);
        };
        if !person.joined {
            self.end(seat, LiveEnd::Broken);
            return Ok(None);
        }
        if !person.may_edit {
            self.tell(seat, LiveTell::Rights { may_edit: false });
            return Ok(None);
        }
        let caller = person.caller.clone();
        if self.whole + self.journal + update.len() > MOST_KEPT {
            self.end(seat, LiveEnd::TooLarge);
            return Ok(None);
        }
        match self.text.edit(update, self.limits.file) {
            Ok(()) => Ok(Some(caller)),
            Err(EditRefused::TooLarge) => {
                self.end(seat, LiveEnd::TooLarge);
                Ok(None)
            }
            Err(EditRefused::Unreadable) => {
                self.end(seat, LiveEnd::Broken);
                Ok(None)
            }
            Err(EditRefused::Broken) => {
                self.end(seat, LiveEnd::Broken);
                Err(())
            }
        }
    }

    async fn save(&mut self) -> Step {
        let Some(unsaved) = &self.unsaved else {
            return Step::On;
        };
        let content = self.text.to_file();
        let by = self.author(&unsaved.by).await;
        match self.file.save(by.as_ref(), self.base, content).await {
            Ok(stored) => {
                self.base = stored.revision;
                self.unsaved = None;
                self.retry_at = None;
                if self.keep_whole().await == Step::Broken {
                    return Step::Broken;
                }
                self.tell_all(&LiveTell::Saved {
                    revision_id: stored.revision,
                    copy: stored.copy,
                });
            }
            Err(trouble) => {
                self.stuck = trouble == SaveTrouble::Gone;
                self.retry_at = Some(Instant::now() + self.limits.retry);
                self.tell_all(&LiveTell::SaveFailed(trouble));
            }
        }
        Step::On
    }

    /// The journal as one state.
    async fn keep_whole(&mut self) -> Step {
        let Ok(state) = self.text.missing_from(&[]) else {
            return Step::Broken;
        };
        let whole = Whole {
            room_id: self.id,
            base: self.base,
            form: self.text.form(),
            state: &state,
            unsaved_by: self.unsaved.as_ref().map(|unsaved| &unsaved.by),
        };
        if self.file.keep_whole(whole).await.is_err() {
            return Step::Broken;
        }
        (self.whole, self.journal) = (state.len(), 0);
        Step::On
    }

    /// The last editor if they still may, else somebody in the room who may, else the owner (`None`).
    async fn author(&self, last: &LiveCaller) -> Option<LiveCaller> {
        let here = self
            .people
            .values()
            .filter(|person| person.may_edit)
            .map(|person| &person.caller);
        for caller in std::iter::once(last).chain(here) {
            if matches!(self.file.access(caller).await, Ok(access) if access.may_edit) {
                return Some(caller.clone());
            }
        }
        None
    }

    async fn recheck(&mut self) {
        let callers: Vec<(Uuid, LiveCaller)> = self
            .people
            .iter()
            .map(|(seat, person)| (*seat, person.caller.clone()))
            .collect();
        for (seat, caller) in callers {
            if self
                .people
                .get(&seat)
                .is_some_and(|person| person.tells.is_closed())
            {
                self.leave(seat);
                continue;
            }
            match self.file.access(&caller).await {
                Ok(access) => {
                    let Some(person) = self.people.get_mut(&seat) else {
                        continue;
                    };
                    let before = std::mem::replace(&mut person.may_edit, access.may_edit);
                    if before != access.may_edit {
                        self.tell(
                            seat,
                            LiveTell::Rights {
                                may_edit: access.may_edit,
                            },
                        );
                    }
                }
                // A look that failed says nothing about the rights; the next one is due soon.
                Err(LiveEnd::Failed) => {}
                Err(end) => self.end(seat, end),
            }
        }
    }

    fn leave(&mut self, seat: Uuid) {
        let Some(person) = self.people.remove(&seat) else {
            return;
        };
        if self.people.is_empty() {
            self.empty_since = Instant::now();
        }
        if person.joined {
            self.tell_all(&LiveTell::PersonLeft(person.number));
        }
    }

    fn end(&mut self, seat: Uuid, end: LiveEnd) {
        if let Some(person) = self.people.get(&seat) {
            // Full or closed: the seat sees its channel end instead.
            let _gone = person.tells.try_send(LiveTell::End(end));
        }
        self.leave(seat);
    }

    fn end_all(&mut self, end: LiveEnd) {
        for (_, person) in self.people.drain() {
            let _gone = person.tells.try_send(LiveTell::End(end));
        }
    }

    /// A person whose queue is full does not read; a missed change would leave a hole in their copy, so they go.
    fn tell(&mut self, seat: Uuid, tell: LiveTell) {
        let sent = self
            .people
            .get(&seat)
            .is_none_or(|person| person.tells.try_send(tell).is_ok());
        if !sent {
            self.leave(seat);
        }
    }

    fn tell_all(&mut self, tell: &LiveTell) {
        self.tell_others(Uuid::nil(), tell);
    }

    fn tell_others(&mut self, not: Uuid, tell: &LiveTell) {
        let seats: Vec<Uuid> = self
            .people
            .iter()
            .filter(|(seat, person)| **seat != not && person.joined)
            .map(|(seat, _)| *seat)
            .collect();
        for seat in seats {
            self.tell(seat, tell.clone());
        }
    }
}

fn introduction(person: &Person) -> LiveTell {
    LiveTell::Person {
        person: person.number,
        may_edit: person.may_edit,
        name: person.name.clone(),
    }
}

/// A new room from the file as it is now, its journal written.
async fn fresh<F: RoomFile>(
    file: &F,
    limits: &LiveLimits,
) -> Result<(Uuid, Uuid, SharedText), LiveEnd> {
    let (base, content) = file.read().await?;
    if content.len() > limits.file {
        return Err(LiveEnd::NotText);
    }
    let text = SharedText::open(&content).map_err(|_| LiveEnd::NotText)?;
    let state = text.missing_from(&[]).map_err(|_| LiveEnd::Failed)?;
    let room_id = Uuid::new_v4();
    let whole = Whole {
        room_id,
        base,
        form: text.form(),
        state: &state,
        unsaved_by: None,
    };
    file.keep_whole(whole).await.map_err(|_| LiveEnd::Failed)?;
    Ok((room_id, base, text))
}

#[cfg(test)]
mod tests;
