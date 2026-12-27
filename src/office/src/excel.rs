use std::time::{Duration, Instant};

use office_shared::{ask, excel, split};
use ooxml_opc::unzip_parts_with_limits;
use serde_json::{from_slice, to_vec};
use sunnycloud_excel::check::MOST_UNPACKED;
use sunnycloud_excel::{Act, Book, Entry, Refusal};

use crate::engine::{Answer, Engine};

/// How long the edits may have taken together that an undo takes out and makes again: that takes up to four times as
/// long, and the server waits half a minute for an answer.
const MOST_AGAIN: Duration = Duration::from_secs(4);

/// The Excel engine: the frames in front of [`Book`].
#[derive(Default)]
pub(crate) struct Excel {
    book: Option<Book>,
    /// The places in the log of the edits since the workbook was opened, and how long each took.
    took: Vec<(u64, Duration)>,
}

impl Excel {
    /// Remembers how long the entry took.
    fn timed<T>(
        &mut self,
        act: &Act,
        take: impl FnOnce(&mut Book) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        let book = self.book.as_mut().ok_or(Refusal::Nothing)?;
        let (place, start) = (book.seen(), Instant::now());
        let taken = take(book)?;
        match act {
            Act::Edit(_) => self.took.push((place, start.elapsed())),
            Act::Undo(place) => self.took.retain(|(at, _)| at != place),
        }
        Ok(taken)
    }

    fn takes_too_long(&self, act: &Act) -> bool {
        let Act::Undo(place) = act else {
            return false;
        };
        let since = self.took.iter().filter(|(at, _)| at >= place);
        since.map(|(_, took)| *took).sum::<Duration>() > MOST_AGAIN
    }

    fn propose(&mut self, payload: &[u8]) -> Answer {
        let read = payload
            .split_first_chunk::<8>()
            .and_then(|(seen, entry)| Some((u64::from_le_bytes(*seen), from_slice(entry).ok()?)));
        let Some((seen, entry)) = read else {
            return Answer::Refused("malformed".into());
        };
        let entry: Entry = entry;
        let act = entry.act.clone();
        if self.takes_too_long(&act) {
            return Answer::Refused(Refusal::TooLongAgo.code());
        }
        match self.timed(&act, |book| book.propose(seen, entry)) {
            Ok(entry) => answer(to_vec(&entry)),
            Err(refusal) => Answer::Refused(refusal.code()),
        }
    }

    fn follow(&mut self, log: &[u8]) -> Result<(), String> {
        let (place, rest) = log.split_first_chunk().ok_or("the log is cut off")?;
        let (now, mut entries) = rest.split_first_chunk().ok_or("the log is cut off")?;
        let book = self.book.as_mut().ok_or("no workbook")?;
        book.starts_at(u64::from_le_bytes(*place), f64::from_le_bytes(*now));
        while !entries.is_empty() {
            let (entry, rest) = split(entries).ok_or("the log is cut off")?;
            let entry: Entry = from_slice(entry).map_err(|error| error.to_string())?;
            self.timed(&entry.act, |book| book.take(&entry))
                .map_err(|error| error.to_string())?;
            entries = rest;
        }
        Ok(())
    }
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
            (excel::PROPOSE, Some(_)) => self.propose(payload),
            (excel::FOLLOW, Some(_)) => answer(self.follow(payload).map(|()| Vec::new())),
            (excel::REMOVED, Some(book)) => Answer::Done(book.removed().join("\n").into()),
            (excel::RENEW, Some(book)) => {
                let renewed = book.renew(payload).map(|()| Vec::new());
                // An undo reaches back to here now.
                self.took.clear();
                answer(renewed)
            }
            _ => Answer::Refused("no such question now".into()),
        }
    }
}

fn answer<E: std::fmt::Display>(done: Result<Vec<u8>, E>) -> Answer {
    done.map_or_else(|error| Answer::Refused(error.to_string()), Answer::Done)
}
