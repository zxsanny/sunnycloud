//! Is everything still in the saved file that nobody touched? Asked in a process of its own before a save is accepted, so
//! that neither the engine that wrote the file nor the server has to be trusted with the answer.

use office_shared::ask;
use sunnycloud_excel::check::lost;

use crate::engine::{Answer, Engine};

pub(crate) struct Check;

impl Engine for Check {
    fn answer(&mut self, question: u8, payload: &[u8]) -> Answer {
        let parts = || {
            let (gone, files) = office_shared::split(payload)?;
            let (original, saved) = office_shared::split(files)?;
            Some((std::str::from_utf8(gone).ok()?, original, saved))
        };
        match (question, parts()) {
            (ask::COMPARE, Some((gone, original, saved))) => match lost(original, saved, gone) {
                Ok(None) => Answer::Done(Vec::new()),
                Ok(Some(what)) => Answer::Refused(what),
                Err(why) => Answer::Unreadable(why),
            },
            _ => Answer::Refused("no such question".into()),
        }
    }
}
