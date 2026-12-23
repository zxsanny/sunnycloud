//! The rooms of the process and the way into them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use contracts::{LiveAsk, LiveCaller, LiveEditing, LiveEnd, LiveSeat, LiveTell};
use sc_observability::{log_info, log_warn};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::journal_repo;
use crate::room::{LiveLimits, Note, Room};
use crate::store::{LivePorts, StoredFile};

/// Notes waiting for a room; people wait when it is behind.
const NOTES: usize = 16;
/// What a person may be behind before they are taken for gone.
const TELLS: usize = 256;

type Rooms = Mutex<HashMap<Uuid, mpsc::Sender<Note>>>;

/// [`LiveEditing`] for the one API process (ADR-002).
pub struct LiveRooms {
    ports: Arc<LivePorts>,
    limits: LiveLimits,
    rooms: Arc<Rooms>,
}

fn lock(rooms: &Rooms) -> MutexGuard<'_, HashMap<Uuid, mpsc::Sender<Note>>> {
    rooms.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LiveRooms {
    pub fn new(ports: LivePorts, limits: LiveLimits) -> Self {
        LiveRooms {
            ports: Arc::new(ports),
            limits,
            rooms: Arc::default(),
        }
    }

    /// After a start: opens a room for every file with a journal, which saves what the last run did not.
    pub async fn recover(&self) {
        let files = match journal_repo::open_files(&self.ports.db).await {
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
            self.room(owner, node, usize::MAX);
        }
    }

    /// The room of the file, opened when there is none; `None` when `most` are open.
    fn room(&self, owner: Uuid, node: Uuid, most: usize) -> Option<mpsc::Sender<Note>> {
        let mut rooms = lock(&self.rooms);
        if let Some(room) = rooms.get(&node).filter(|room| !room.is_closed()) {
            return Some(room.clone());
        }
        rooms.retain(|_, room| !room.is_closed());
        if rooms.len() >= most {
            return None;
        }
        let (sender, notes) = mpsc::channel(NOTES);
        rooms.insert(node, sender.clone());
        let file = StoredFile {
            ports: Arc::clone(&self.ports),
            owner,
            node,
            limit: self.limits.file,
        };
        tokio::spawn(host(file, self.limits, notes, Arc::clone(&self.rooms)));
        Some(sender)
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

/// One room from its opening to its end.
async fn host(
    file: StoredFile,
    limits: LiveLimits,
    mut notes: mpsc::Receiver<Note>,
    rooms: Arc<Rooms>,
) {
    let node = file.node;
    match Room::open(file, limits).await {
        Ok(room) => {
            room.run(notes, |notes| {
                let mut rooms = lock(&rooms);
                // The map holds one sender; a second one is somebody on the way in.
                let nobody = notes.is_empty() && notes.sender_strong_count() == 1;
                if nobody {
                    rooms.remove(&node);
                }
                nobody
            })
            .await;
        }
        Err(end) => {
            // From here on the next one to come opens a new room.
            notes.close();
            while let Some(note) = notes.recv().await {
                if let Note::Enter { tells, .. } = note {
                    let _gone = tells.try_send(LiveTell::End(end));
                }
            }
        }
    }
}

#[async_trait]
impl LiveEditing for LiveRooms {
    async fn enter(&self, caller: LiveCaller, node_id: Uuid) -> Result<Box<dyn LiveSeat>, LiveEnd> {
        let access = self.ports.access(&caller, node_id).await?;
        let name = self.name_of(caller.account).await;
        let room = self
            .room(access.owner, node_id, self.limits.rooms)
            .ok_or(LiveEnd::Full)?;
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
