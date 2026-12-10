use std::io;

use bytes::Bytes;
use sc_clock::{Timestamp, parse_rfc3339, rfc3339};

/// Size and modification time (nanoseconds since the Unix epoch) of a source file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct FileIdentity {
    pub size: u64,
    pub mtime_ns: i64,
}

impl FileIdentity {
    /// The modification time as the `client_mtime` of an upload, floored to the microsecond the server keeps. Every
    /// `i64` of nanoseconds lies in the years 1677 to 2262, so the server can read all of them.
    pub fn client_mtime(&self) -> String {
        rfc3339(Timestamp::from_unix_micros(
            self.mtime_ns.div_euclid(NANOS_PER_MICRO),
        ))
    }
}

const NANOS_PER_MICRO: i64 = 1000;

/// The file time of a revision's `client_mtime`; `None` for a text or a year that no local file can carry.
pub(crate) fn mtime_ns_of(client_mtime: &str) -> Option<i64> {
    parse_rfc3339(client_mtime)?
        .as_unix_micros()
        .checked_mul(NANOS_PER_MICRO)
}

/// A local file the core uploads or hashes. Re-read `identity` before commit: a change is `SourceChanged`.
// The contract fixes the method set (`len`, `read_at`, `identity`); an empty file is `len() == 0`.
#[allow(clippy::len_without_is_empty)]
pub trait FileSource: Send + Sync {
    fn len(&self) -> io::Result<u64>;

    /// At most one block (`BLOCK_SIZE`) per call; fewer bytes only at the end of the file.
    fn read_at(&self, offset: u64, len: u32) -> io::Result<Bytes>;

    fn identity(&self) -> io::Result<FileIdentity>;
}

/// The target of a download. It receives verified blocks only, in order.
pub trait DownloadSink: Send + Sync {
    fn write_verified(&self, offset: u64, bytes: Bytes) -> io::Result<()>;

    /// `verified` is true only after the whole-file rollup matched.
    fn finish(&self, verified: bool) -> io::Result<()>;
}

/// Progress of one operation. `on_progress` must be cheap; the unit (bytes or blocks) is chosen by each
/// operation and counts acknowledged work only.
#[cfg_attr(feature = "uniffi", uniffi::export(with_foreign))]
pub trait ProgressSink: Send + Sync {
    fn on_progress(&self, done: u64, total: u64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_time_travels_as_wire_text_and_comes_back_to_the_microsecond() {
        // Arrange
        let times = [0, 1_793_956_272_123_456_789, -1, i64::MIN, i64::MAX];

        // Act
        let texts = times.map(|mtime_ns| FileIdentity { size: 1, mtime_ns }.client_mtime());
        let back: Vec<Option<i64>> = texts.iter().map(|text| mtime_ns_of(text)).collect();

        // Assert
        assert_eq!(texts[1], "2026-11-06T09:11:12.123456Z");
        assert_eq!(
            back,
            [
                Some(0),
                Some(1_793_956_272_123_456_000),
                Some(-1000),
                None, // floored below the earliest file time
                Some(9_223_372_036_854_775_000),
            ]
        );
    }

    #[test]
    fn a_revision_time_no_file_can_carry_is_none() {
        // Arrange
        let texts = [
            "",
            "yesterday",
            "0001-01-01T00:00:00Z",
            "9999-12-31T23:59:59Z",
        ];

        // Act
        let times = texts.map(mtime_ns_of);

        // Assert
        assert_eq!(times, [None; 4]);
    }
}
