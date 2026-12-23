//! Is everything still in the saved file that nobody touched? Asked in a process of its own before a save is accepted, so
//! that neither the engine that wrote the file nor the server has to be trusted with the answer.

use std::collections::HashMap;

use office_shared::ask;
use ooxml_opc::unzip_parts_with_limits;
use quick_xml::Reader;
use quick_xml::events::Event;

use crate::MOST_UNPACKED;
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

/// The first thing the saved file lost, in words; `gone` names the parts that may be missing, one a line. `Err` when the
/// original itself cannot be read.
pub fn lost(original: &[u8], saved: &[u8], gone: &str) -> Result<Option<String>, String> {
    let original = unzip_parts_with_limits(original, MOST_UNPACKED)?;
    let saved: HashMap<String, Vec<u8>> = match unzip_parts_with_limits(saved, MOST_UNPACKED) {
        Ok(parts) => parts.into_iter().collect(),
        Err(why) => return Ok(Some(format!("the saved file cannot be read: {why}"))),
    };
    for (name, before) in &original {
        let Some(after) = saved.get(name) else {
            if gone.lines().any(|gone| gone == name) {
                continue;
            }
            return Ok(Some(format!("{name} is missing")));
        };
        if !is_xml(name) && before != after {
            return Ok(Some(format!("{name} has changed")));
        }
    }
    // A part that came broken and was kept as it was is not our loss.
    let came_so = |name: &str, bytes: &[u8]| {
        original
            .iter()
            .any(|(was, before)| was == name && before == bytes)
    };
    Ok(saved
        .iter()
        .find(|(name, bytes)| is_xml(name) && !well_formed(bytes) && !came_so(name, bytes))
        .map(|(name, _)| format!("{name} is damaged")))
}

fn is_xml(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".xml", ".rels", ".vml"]
        .iter()
        .any(|end| name.ends_with(end))
}

fn well_formed(part: &[u8]) -> bool {
    let mut reader = Reader::from_reader(part);
    let mut depth = 0_u32;
    let mut roots = 0_u32;
    loop {
        match reader.read_event() {
            Ok(Event::Start(_)) => {
                roots += u32::from(depth == 0);
                depth += 1;
            }
            Ok(Event::Empty(_)) => roots += u32::from(depth == 0),
            Ok(Event::End(_)) => depth -= 1,
            Ok(Event::Eof) => return depth == 0 && roots == 1,
            Ok(_) => {}
            Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::lost;

    type Parts<'a> = &'a [(&'a str, &'a str)];

    fn file(parts: Parts) -> Vec<u8> {
        let parts: Vec<_> = parts
            .iter()
            .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()))
            .collect();
        ooxml_opc::rezip_parts(&parts).expect("a zip")
    }

    const OPENED: Parts = &[
        ("xl/workbook.xml", "<book><sheet/></book>"),
        ("xl/media/image1.png", "pixels"),
        ("xl/calcChain.xml", "<chain/>"),
        ("customXml/odd.xml", "<never closed>"),
    ];

    /// What the check says of `OPENED` after `change`, when the calculation chain may be missing.
    fn said(change: impl Fn(&mut Vec<(&'static str, &'static str)>)) -> Option<String> {
        let mut parts = OPENED.to_vec();
        change(&mut parts);
        lost(&file(OPENED), &file(&parts), "xl/calcChain.xml").expect("the original is readable")
    }

    #[test]
    fn a_file_with_everything_in_it_passes() {
        assert_eq!(said(|_| {}), None);
        assert_eq!(
            said(|parts| parts[0].1 = "<book><sheet/><sheet/></book>"),
            None
        );
        assert_eq!(said(|parts| parts.push(("xl/new.xml", "<new/>"))), None);
        assert_eq!(
            said(|parts| parts.retain(|part| part.0 != "xl/calcChain.xml")),
            None
        );
    }

    #[test]
    fn a_file_that_lost_something_is_refused_with_its_name() {
        let missing = said(|parts| parts.retain(|part| part.0 != "xl/media/image1.png"));
        assert_eq!(missing.as_deref(), Some("xl/media/image1.png is missing"));
        let renamed = said(|parts| parts[0].0 = "xl/Workbook.xml");
        assert_eq!(renamed.as_deref(), Some("xl/workbook.xml is missing"));
        let changed = said(|parts| parts[1].1 = "pixel");
        assert_eq!(changed.as_deref(), Some("xl/media/image1.png has changed"));
    }

    #[test]
    fn a_damaged_part_is_refused_unless_it_came_so() {
        for damaged in ["<book><sheet></book>", "<book>", "", "<a/><b/>"] {
            let said = said(|parts| parts[0].1 = damaged);
            assert_eq!(
                said.as_deref(),
                Some("xl/workbook.xml is damaged"),
                "{damaged}"
            );
        }
        let cut = lost(&file(OPENED), &file(OPENED)[..40], "").expect("readable");
        assert!(cut.is_some_and(|what| what.contains("cannot be read")));
        assert!(lost(b"no zip", &file(OPENED), "").is_err());
    }
}
