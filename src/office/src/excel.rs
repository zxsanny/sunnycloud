use office_shared::{ask, excel, split};
use ooxml_opc::unzip_parts_with_limits;
use serde_json::{from_slice, to_vec};
use sunnycloud_excel::{Book, Entry};

use crate::MOST_UNPACKED;
use crate::engine::{Answer, Engine};

/// The Excel engine: the frames in front of [`Book`].
#[derive(Default)]
pub(crate) struct Excel {
    book: Option<Book>,
}

impl Engine for Excel {
    fn answer(&mut self, question: u8, payload: &[u8]) -> Answer {
        match (question, &mut self.book) {
            (ask::OPEN, None) => {
                // The engine's own limit is above the memory this process gets.
                if let Err(why) = unzip_parts_with_limits(payload, MOST_UNPACKED) {
                    return Answer::Unreadable(why);
                }
                match Book::open(payload, 0) {
                    Ok(book) => {
                        self.book = Some(book);
                        Answer::Done(Vec::new())
                    }
                    Err(error) => Answer::Unreadable(error.to_string()),
                }
            }
            (ask::SAVE, Some(book)) => answer(book.save()),
            (excel::PROPOSE, Some(book)) => propose(book, payload),
            (excel::FOLLOW, Some(book)) => answer(follow(book, payload).map(|()| Vec::new())),
            (excel::REMOVED, Some(book)) => Answer::Done(book.removed().join("\n").into()),
            (excel::RENEW, Some(book)) => answer(book.renew(payload).map(|()| Vec::new())),
            _ => Answer::Refused("no such question now".into()),
        }
    }
}

fn answer<E: std::fmt::Display>(done: Result<Vec<u8>, E>) -> Answer {
    done.map_or_else(|error| Answer::Refused(error.to_string()), Answer::Done)
}

fn propose(book: &mut Book, payload: &[u8]) -> Answer {
    let read = payload
        .split_first_chunk::<8>()
        .and_then(|(seen, entry)| Some((u64::from_le_bytes(*seen), from_slice(entry).ok()?)));
    let Some((seen, entry)) = read else {
        return Answer::Refused("malformed".into());
    };
    match book.propose(seen, entry) {
        Ok(entry) => answer(to_vec(&entry)),
        Err(refusal) => Answer::Refused(refusal.code()),
    }
}

fn follow(book: &mut Book, log: &[u8]) -> Result<(), String> {
    let (place, rest) = log.split_first_chunk().ok_or("the log is cut off")?;
    let (now, mut entries) = rest.split_first_chunk().ok_or("the log is cut off")?;
    book.starts_at(u64::from_le_bytes(*place), f64::from_le_bytes(*now));
    while !entries.is_empty() {
        let (entry, rest) = split(entries).ok_or("the log is cut off")?;
        let entry: Entry = from_slice(entry).map_err(|error| error.to_string())?;
        book.take(&entry).map_err(|error| error.to_string())?;
        entries = rest;
    }
    Ok(())
}
