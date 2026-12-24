//! The rooms of the process and the way into them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use contracts::{LiveAsk, LiveCaller, LiveEditing, LiveEnd, LiveSeat, LiveTell};
use sc_observability::{log_info, log_warn};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::journal_repo;
use crate::room::{Ended, Idle, LiveLimits, Note, Room};
use crate::store::{LivePorts, StoredFile};

/// Notes waiting for a room; people wait when it is behind.
const NOTES: usize = 16;
/// What a person may be behind before they are taken for gone.
const TELLS: usize = 256;

/// The longest pause between tries to open a room whose journal cannot be read.
const LONGEST_WAIT: Duration = Duration::from_secs(3600);

/// The way into an open room.
struct Door {
    notes: mpsc::Sender<Note>,
    idle: Idle,
}

type Doors = HashMap<Uuid, Door>;

/// [`LiveEditing`] for the one API process (ADR-002).
pub struct LiveRooms(Arc<House>);

struct House {
    ports: Arc<LivePorts>,
    limits: LiveLimits,
    doors: Mutex<Doors>,
}

impl LiveRooms {
    pub fn new(ports: LivePorts, limits: LiveLimits) -> Self {
        LiveRooms(Arc::new(House {
            ports: Arc::new(ports),
            limits,
            doors: Mutex::default(),
        }))
    }

    /// After a start: opens a room for every file with a journal, which saves what the last run did not.
    pub async fn recover(&self) {
        let files = match journal_repo::open_files(&self.0.ports.db).await {
            Ok(files) => files,
            // Nothing is lost: a journal is also read when somebody opens the file.
            Err(error) => {
                log_warn!("live editing journals were not read", err = &error);
                return;
            }
        };
        if !files.is_empty() {
            log_info!("live editing goes on with the files left open");
        }
        for (owner, node) in files {
            self.0.open_again(owner, node, self.0.limits.retry);
        }
    }
}

impl House {
    fn doors(&self) -> MutexGuard<'_, Doors> {
        self.doors.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The room of the file, opened when there is none; `None` when the house is full of rooms in use.
    fn room(self: &Arc<Self>, owner: Uuid, node: Uuid) -> Option<mpsc::Sender<Note>> {
        let mut doors = self.doors();
        if let Some(door) = doors.get(&node).filter(|door| !door.notes.is_closed()) {
            return Some(door.notes.clone());
        }
        doors.retain(|_, door| !door.notes.is_closed());
        if doors.len() >= self.limits.rooms && !make_room(&doors) {
            return None;
        }
        Some(self.build(&mut doors, owner, node, None))
    }

    /// Opens the room of a file that may have unsaved edits in its journal, without anybody asking for it. When that
    /// fails it is tried again after `wait`, and then ever later.
    fn open_again(self: &Arc<Self>, owner: Uuid, node: Uuid, wait: Duration) {
        let mut doors = self.doors();
        let is_open = doors.get(&node).is_some_and(|door| !door.notes.is_closed());
        if !is_open {
            self.build(&mut doors, owner, node, Some(wait));
        }
    }

    fn build(
        self: &Arc<Self>,
        doors: &mut Doors,
        owner: Uuid,
        node: Uuid,
        wait: Option<Duration>,
    ) -> mpsc::Sender<Note> {
        let (sender, notes) = mpsc::channel(NOTES);
        let idle = Idle::default();
        let door = Door {
            notes: sender.clone(),
            idle: Arc::clone(&idle),
        };
        doors.insert(node, door);
        let file = StoredFile {
            ports: Arc::clone(&self.ports),
            owner,
            node,
            limits: self.limits,
        };
        tokio::spawn(host(Arc::clone(self), file, notes, idle, wait));
        sender
    }

    async fn name_of(&self, account: Uuid) -> String {
        match self.ports.people.describe(account, &[account]).await {
            Ok(mut people) => people.pop().map_or_else(String::new, |person| person.name),
            Err(error) => {
                log_warn!("the name of a live editor was not read", err = &error);
                String::new()
            }
        }
    }
}

/// Ends the room that has been empty the longest; `false` when none is.
fn make_room(doors: &Doors) -> bool {
    let since = |door: &Door| *door.idle.lock().unwrap_or_else(PoisonError::into_inner);
    let oldest = doors
        .values()
        .filter_map(|door| Some((since(door)?, door)))
        .min_by_key(|(since, _)| *since);
    let Some((_, door)) = oldest else {
        return false;
    };
    // Not twice for two people.
    *door.idle.lock().unwrap_or_else(PoisonError::into_inner) = None;
    door.notes.try_send(Note::MakeRoom).is_ok()
}

/// One room from its opening to its end.
async fn host(
    house: Arc<House>,
    file: StoredFile,
    mut notes: mpsc::Receiver<Note>,
    idle: Idle,
    wait: Option<Duration>,
) {
    let (owner, node) = (file.owner, file.node);
    let again = match Room::open(file, house.limits).await {
        Ok(room) => {
            let may_close = |notes: &mpsc::Receiver<Note>| {
                let mut doors = house.doors();
                // The door holds one sender; a second one is somebody on the way in.
                let nobody = notes.is_empty() && notes.sender_strong_count() == 1;
                if nobody {
                    doors.remove(&node);
                }
                nobody
            };
            let ended = room.run(notes, idle, may_close).await;
            // One that was opened again without anybody asking, and broke again, waits ever longer.
            let next = wait.map_or(house.limits.retry, |wait| (wait * 2).min(LONGEST_WAIT));
            (ended == Ended::Broken).then_some(next)
        }
        Err(end) => {
            // From here on the next one to come opens a new room.
            notes.close();
            while let Some(note) = notes.recv().await {
                if let Note::Enter { tells, .. } = note {
                    let _gone = tells.try_send(LiveTell::End(end));
                }
            }
            wait.filter(|_| end == LiveEnd::Failed)
                .map(|wait| (wait * 2).min(LONGEST_WAIT))
        }
    };
    // What the journal has and the file has not must not wait for somebody to open the file.
    if let Some(wait) = again {
        tokio::time::sleep(wait).await;
        house.open_again(owner, node, wait);
    }
}

#[async_trait]
impl LiveEditing for LiveRooms {
    async fn enter(&self, caller: LiveCaller, node_id: Uuid) -> Result<Box<dyn LiveSeat>, LiveEnd> {
        let access = self.0.ports.access(&caller, node_id).await?;
        let name = self.0.name_of(caller.account).await;
        let room = self.0.room(access.owner, node_id).ok_or(LiveEnd::Full)?;
        let (tells, heard) = mpsc::channel(TELLS);
        let seat = Uuid::new_v4();
        let enter = Note::Enter {
            seat,
            caller,
            access,
            name,
            tells,
        };
        room.send(enter).await.map_err(|_| LiveEnd::Failed)?;
        Ok(Box::new(Seat { seat, room, heard }))
    }

    fn in_use(&self, node_id: Uuid) -> bool {
        let doors = self.0.doors();
        let open = doors.get(&node_id).filter(|door| !door.notes.is_closed());
        // A room marks the time since it is empty and saved.
        open.is_some_and(|door| {
            let idle = door.idle.lock().unwrap_or_else(PoisonError::into_inner);
            idle.is_none()
        })
    }
}

struct Seat {
    seat: Uuid,
    room: mpsc::Sender<Note>,
    heard: mpsc::Receiver<LiveTell>,
}

#[async_trait]
impl LiveSeat for Seat {
    async fn next(&mut self) -> LiveTell {
        // Closed without a word: the room ended, or this person was too slow to be told.
        let told = self.heard.recv().await;
        told.unwrap_or(LiveTell::End(LiveEnd::Slow))
    }

    async fn ask(&mut self, ask: LiveAsk) {
        let note = Note::Ask {
            seat: self.seat,
            ask,
        };
        // A room that ended says so through `next`.
        let _ended = self.room.send(note).await;
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        // When the room is behind it finds the closed channel at its next look.
        let _behind = self.room.try_send(Note::Leave { seat: self.seat });
    }
}
