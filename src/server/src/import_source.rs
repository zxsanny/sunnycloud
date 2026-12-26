//! The source folder of `admin import` on disk: a planned file is opened without following a link at any level, and
//! names from the folder are shown without the control characters a terminal obeys.

use std::fs::File;
use std::path::Path;

use contracts::SkipReason;
use rustix::fs::{Mode, OFlags, openat};
use rustix::io::Errno;

/// `NONBLOCK`: a named pipe put in a file's place does not hold the open.
const FLAGS: OFlags = OFlags::RDONLY
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);

/// Opens the regular file at `path` below `root`, one level at a time: whoever can write in the source folder may put
/// a link where the walk saw a file or a folder, and the import must not read what it points to.
pub(crate) fn open_file(root: &Path, path: &[String]) -> Result<File, SkipReason> {
    let mut at = File::open(root).map_err(unreadable)?;
    for name in path {
        at = match openat(&at, name.as_str(), FLAGS, Mode::empty()) {
            Ok(opened) => File::from(opened),
            Err(Errno::LOOP) => return Err(SkipReason::Link),
            Err(error) => return Err(unreadable(error.into())),
        };
    }
    if at.metadata().map_err(unreadable)?.is_file() {
        Ok(at)
    } else {
        Err(SkipReason::Unreadable("not a regular file".to_owned()))
    }
}

fn unreadable(error: std::io::Error) -> SkipReason {
    SkipReason::Unreadable(error.to_string())
}

/// `text` with each control character and each mark that turns the reading order written out (`\u{1b}`).
pub(crate) fn printable(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    for ch in text.chars() {
        let turns = matches!(
            ch,
            '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
        );
        if ch.is_control() || turns {
            shown.extend(ch.escape_unicode());
        } else {
            shown.push(ch);
        }
    }
    shown
}

#[cfg(test)]
mod tests;
