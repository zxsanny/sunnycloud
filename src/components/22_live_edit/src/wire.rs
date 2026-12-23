//! What a browser may send, checked before the merge library reads it. The library decodes any kind of content, some of
//! it by calling itself for every level of nesting, so a small update could use up the stack and with it the whole
//! process; it also keeps what it cannot place yet. An edit of a text is only ever inserted text and deletions, on top
//! of edits the room has.

use std::collections::HashMap;

use crate::text::ROOT;

/// `yjs` update format, version 1: the kind of a block is in the low bits of its first byte.
const COLLECTED: u8 = 0;
const DELETED: u8 = 1;
const STRING: u8 = 4;
const KIND: u8 = 0b1_1111;
const MAP_KEY: u8 = 1 << 5;
const RIGHT_ORIGIN: u8 = 1 << 6;
const ORIGIN: u8 = 1 << 7;

struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn byte(&mut self) -> Option<u8> {
        let (first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(*first)
    }

    fn number(&mut self) -> Option<u64> {
        let mut value = 0;
        for shift in (0..63).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn short(&mut self) -> Option<u32> {
        u32::try_from(self.number()?).ok()
    }

    fn string(&mut self) -> Option<&'a str> {
        let length = usize::try_from(self.number()?).ok()?;
        let (string, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        std::str::from_utf8(string).ok()
    }

    /// An author and a place in their edits.
    fn id(&mut self) -> Option<(u64, u32)> {
        Some((self.number()?, self.short()?))
    }
}

/// `None` when the update is not an edit of a text whose authors' edits are `known` up to there. Else whether it brings
/// anything that is not known.
pub(crate) fn check_edit(update: &[u8], known: impl Fn(u64) -> u32) -> Option<bool> {
    let mut bytes = Bytes(update);
    let mut ends: HashMap<u64, u32> = HashMap::new();
    let mut needed = Vec::new();
    let mut adds = false;
    for _ in 0..bytes.short()? {
        let blocks = bytes.short()?;
        let (author, start) = bytes.id()?;
        if start > known(author) {
            return None;
        }
        let mut end = start;
        for _ in 0..blocks {
            end = end.checked_add(block(&mut bytes, &mut needed)?)?;
        }
        adds |= end > known(author);
        if ends.insert(author, end).is_some() {
            return None;
        }
    }
    for _ in 0..bytes.short()? {
        let author = bytes.number()?;
        for _ in 0..bytes.short()? {
            let (start, length) = (bytes.short()?, bytes.short()?);
            if let Some(last) = start.checked_add(length)?.checked_sub(1) {
                needed.push((author, last));
            }
        }
    }
    let is_there = |(author, at): &(u64, u32)| {
        *at < known(*author) || ends.get(author).is_some_and(|end| at < end)
    };
    (bytes.0.is_empty() && needed.iter().all(is_there)).then_some(adds)
}

/// The length of the next block, in the UTF-16 units the authors count in.
fn block(bytes: &mut Bytes<'_>, needed: &mut Vec<(u64, u32)>) -> Option<u32> {
    let info = bytes.byte()?;
    if info == COLLECTED {
        return bytes.short();
    }
    if info & MAP_KEY != 0 {
        return None;
    }
    for origin in [ORIGIN, RIGHT_ORIGIN] {
        if info & origin != 0 {
            needed.push(bytes.id()?);
        }
    }
    // Only a block without neighbours names what it is in.
    if info & (ORIGIN | RIGHT_ORIGIN) == 0 && (bytes.short()? != 1 || bytes.string()? != ROOT) {
        return None;
    }
    match info & KIND {
        DELETED => bytes.short(),
        STRING => {
            let string = bytes.string()?;
            // Lines end with LF inside; a CR would count as a line in the browser and not here.
            let inside = !string.contains('\r');
            let length = u32::try_from(string.encode_utf16().count()).ok()?;
            inside.then_some(length)
        }
        _ => None,
    }
}

/// Whether the count at the start is the true one: the library reserves memory for it before it reads on.
pub(crate) fn is_state_vector(vector: &[u8]) -> bool {
    let mut bytes = Bytes(vector);
    let whole = (|| {
        for _ in 0..bytes.short()? {
            bytes.id()?;
        }
        Some(bytes.0.is_empty())
    })();
    whole == Some(true)
}
