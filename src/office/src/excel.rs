use office_shared::ask;
use ooxml_opc::unzip_parts_with_limits;
use sunnycloud_excel::Book;

use crate::MOST_UNPACKED;
use crate::engine::{Answer, Engine};

/// The Excel engine: the frames in front of [`Book`].
#[derive(Default)]
pub(crate) struct Excel {
    book: Option<Book>,
}

impl Engine for Excel {
    fn answer(&mut self, question: u8, payload: &[u8]) -> Answer {
        match (question, &self.book) {
            (ask::OPEN, None) => {
                // The engine's own limit is above the memory this process gets.
                if let Err(why) = unzip_parts_with_limits(payload, MOST_UNPACKED) {
                    return Answer::Unreadable(why);
                }
                match Book::open(payload) {
                    Ok(book) => {
                        self.book = Some(book);
                        Answer::Done(Vec::new())
                    }
                    Err(error) => Answer::Unreadable(error.to_string()),
                }
            }
            (ask::SAVE, Some(book)) => match book.save() {
                Ok(file) => Answer::Done(file),
                Err(error) => Answer::Refused(error.to_string()),
            },
            _ => Answer::Refused("no such question now".into()),
        }
    }
}
