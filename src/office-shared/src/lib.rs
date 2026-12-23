//! What the server and an office engine say to each other (contract `office_process.md`). One connection is one engine
//! process: the server names the engine in a first line, then each question gets one answer.

/// Starts nothing but the save check: is everything still in the saved file that nobody touched?
pub const CHECK: &str = "check";
pub const EXCEL: &str = "excel";
pub const WORD: &str = "word";

/// Bytes of the largest message either side takes. The largest files, twice, for the check, and room for the rest.
pub const MOST_BYTES: usize = 64 << 20;

/// Bytes of the longest first line, with its end.
pub const LONGEST_NAME: usize = 16;

/// Questions every file engine answers. An engine may have more, from 16 up.
pub mod ask {
    /// The file. Answered with nothing.
    pub const OPEN: u8 = 1;
    /// Answered with the file as it is now.
    pub const SAVE: u8 = 2;
    /// To the `check` engine: the names of the sheets that people took out, one a line, then the file as it was opened, then
    /// the saved one, each of the first two behind its length as a u32.
    pub const COMPARE: u8 = 1;
}

/// Questions of the Excel engine alone.
pub mod excel {
    /// How many edits its author had seen, as a u64, and the edit. Answered with the edit as it goes into the log.
    pub const PROPOSE: u8 = 16;
    /// How many edits of the log the opened file has in it, as a u64, the time in its formulas, as an f64 in
    /// days since the end of 1899, and those after them, each behind its length as a
    /// u32. Asked before any other. Answered with nothing.
    pub const FOLLOW: u8 = 17;
    /// Answered with the names of the sheets that were taken out since the file was opened, one a line.
    pub const REMOVED: u8 = 18;
    /// The file the engine has just saved, to go on from.
    pub const RENEW: u8 = 19;
}

/// Questions of the Word engine alone (`src/word/src/engine.ts`).
pub mod word {
    /// Answered with the shared state as it is now. The first time the engine also tries whether an edit of this file
    /// can be saved, and refuses the file when not.
    pub const STATE: u8 = 16;
    /// A state and the edits since, each behind its length as a u32, in place of the first `STATE`. Answered with
    /// nothing.
    pub const FOLLOW: u8 = 17;
    /// An edit of a person. Answered with nothing; one that is no edit of this document ends the engine.
    pub const EDIT: u8 = 18;
}

/// The first byte of an answer.
pub mod answer {
    pub const OK: u8 = 0;
    /// Not done, and nothing changed; the text says why.
    pub const REFUSED: u8 = 1;
    /// These bytes are no file of this kind, or one above the limits.
    pub const UNREADABLE: u8 = 2;
}

/// The bytes before a message: its length as a little-endian u32, counted from the kind on, and the kind.
pub fn head(kind: u8, length: usize) -> Option<[u8; 5]> {
    let whole = u32::try_from(length.checked_add(1)?).ok()?;
    let [a, b, c, d] = whole.to_le_bytes();
    (length <= MOST_BYTES).then_some([a, b, c, d, kind])
}

/// The kind of the message behind this head and the bytes that follow; `None` when no side sends that.
pub fn read_head(head: [u8; 5]) -> Option<(u8, usize)> {
    let [a, b, c, d, kind] = head;
    let length = usize::try_from(u32::from_le_bytes([a, b, c, d]))
        .ok()?
        .checked_sub(1)?;
    (length <= MOST_BYTES).then_some((kind, length))
}

/// Splits what stands behind its length as a u32 from the rest.
pub fn split(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (length, rest) = bytes.split_first_chunk::<4>()?;
    rest.split_at_checked(usize::try_from(u32::from_le_bytes(*length)).ok()?)
}
