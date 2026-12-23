//! Is everything still in the saved file that nobody touched? Asked in a process of its own before a save is accepted, so
//! that neither the engine that wrote the file nor the server has to be trusted with the answer.

use std::collections::HashMap;

use office_shared::ask;
use ooxml_opc::unzip_parts_with_limits;
use quick_xml::Reader;
use quick_xml::events::Event;
use sunnycloud_excel::parts;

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

/// The first thing the saved file lost, in words; `gone` names the sheets that people took out, one a line. `Err` when
/// the original itself cannot be read.
pub fn lost(original: &[u8], saved: &[u8], gone: &str) -> Result<Option<String>, String> {
    let original = unzip_parts_with_limits(original, MOST_UNPACKED)?;
    // Names of parts are the same in capitals and small letters.
    let saved: HashMap<String, Vec<u8>> = match unzip_parts_with_limits(saved, MOST_UNPACKED) {
        Ok(parts) => {
            let small = |(name, bytes): (String, _)| (name.to_lowercase(), bytes);
            parts.into_iter().map(small).collect()
        }
        Err(why) => return Ok(Some(format!("the saved file cannot be read: {why}"))),
    };
    let may_go = parts::only_for(&original, gone);
    for (name, before) in &original {
        let Some(after) = saved.get(&name.to_lowercase()) else {
            if may_go.contains(name) {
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
            .any(|(was, before)| was.to_lowercase() == name && before == bytes)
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
        (
            "_rels/.rels",
            r#"<r><Relationship Id="a" Target="xl/workbook.xml"/></r>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<book><sheet name="One" r:id="r1"/><sheet name="Two" r:id="r2"/></book>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<r><Relationship Id="r1" Target="sheets/1.xml"/><Relationship Id="r2" Target="/xl/sheets/2.xml"/></r>"#,
        ),
        ("xl/sheets/1.xml", "<sheet/>"),
        ("xl/sheets/2.xml", "<sheet/>"),
        (
            "xl/sheets/_rels/1.xml.rels",
            r#"<r><Relationship Id="a" Target="../media/image1.png"/></r>"#,
        ),
        (
            "xl/sheets/_rels/2.xml.rels",
            r#"<r><Relationship Id="a" Target="../media/image1.png"/><Relationship Id="b" Target="../media/image2.png"/></r>"#,
        ),
        ("xl/media/image1.png", "pixels"),
        ("xl/media/image2.png", "pixels"),
        ("xl/calcChain.xml", "<chain/>"),
        ("customXml/odd.xml", "<never closed>"),
    ];
    const BOOK: usize = 1;
    const IMAGE: usize = 7;

    /// What the check says of `OPENED` after `change`, when nobody took a sheet out.
    fn said(change: impl Fn(&mut Vec<(&'static str, &'static str)>)) -> Option<String> {
        said_without("", change)
    }

    fn said_without(
        gone: &str,
        change: impl Fn(&mut Vec<(&'static str, &'static str)>),
    ) -> Option<String> {
        let mut parts = OPENED.to_vec();
        change(&mut parts);
        lost(&file(OPENED), &file(&parts), gone).expect("the original is readable")
    }

    #[test]
    fn a_sheet_taken_out_takes_only_what_nothing_else_needs() {
        let own = |name: &str| {
            ["2.xml", "2.xml.rels", "image2.png"]
                .iter()
                .any(|own| name.ends_with(own))
        };
        assert_eq!(
            said_without("Two", |parts| parts.retain(|part| !own(part.0))),
            None
        );
        let whole = said(|parts| parts.retain(|part| !own(part.0)));
        assert_eq!(whole.as_deref(), Some("xl/sheets/2.xml is missing"));
        let shared = said_without("Two", |parts| {
            parts.remove(IMAGE);
        });
        assert_eq!(shared.as_deref(), Some("xl/media/image1.png is missing"));
    }

    #[test]
    fn a_file_with_everything_in_it_passes() {
        assert_eq!(said(|_| {}), None);
        assert_eq!(
            said(|parts| parts[BOOK].1 = "<book><sheet/><sheet/></book>"),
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
        let renamed = said(|parts| parts[IMAGE].0 = "xl/media/Image1.png");
        assert_eq!(renamed, None);
        let changed = said(|parts| parts[IMAGE].1 = "pixel");
        assert_eq!(changed.as_deref(), Some("xl/media/image1.png has changed"));
    }

    #[test]
    fn a_damaged_part_is_refused_unless_it_came_so() {
        for damaged in ["<book><sheet></book>", "<book>", "", "<a/><b/>"] {
            let said = said(|parts| parts[BOOK].1 = damaged);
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
