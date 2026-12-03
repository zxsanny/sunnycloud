//! Planting `out/result.<ext>`: the regular file of a well-behaved runner, or the hostile file of a compromised one.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, FileType, Mode, RenameFlags, mknodat, renameat_with};

use crate::script::Output;

/// The name beside `out/result.<ext>` under which a `swap` output's symlink waits for its first exchange.
const SWAP_PARTNER: &str = ".swap";

pub(crate) fn swap_partner(path: &Path) -> PathBuf {
    path.with_file_name(SWAP_PARTNER)
}

/// Exchanges `path` with its swap partner `times` times (`renameat2(RENAME_EXCHANGE)`, atomic: the name always
/// holds one of the two files), stopping at the first error, which is how the supervisor clearing `out/` ends the
/// race. No entry is created or removed. Returns the exchanges made and the error that stopped them.
pub(crate) fn swap(path: &Path, times: u32) -> (u32, Option<io::Error>) {
    let partner = swap_partner(path);
    for done in 0..times {
        if let Err(errno) = renameat_with(CWD, path, CWD, &partner, RenameFlags::EXCHANGE) {
            return (done, Some(errno.into()));
        }
    }
    (times, None)
}

/// Puts `output` at `path` (`content` is the body of a regular file) and returns the `bytes` the answer reports:
/// the size of the regular file behind it, else [`Output::reported_bytes`].
pub(crate) fn plant(
    path: &Path,
    output: &Output,
    content: &[u8],
    in_dir: &Path,
) -> io::Result<u64> {
    match output {
        Output::File => {
            fs::write(path, content)?;
            Ok(u64::try_from(content.len()).unwrap_or(u64::MAX).max(1))
        }
        Output::Bytes(bytes) => {
            fs::write(path, bytes)?;
            Ok(output.reported_bytes())
        }
        Output::Absent => Ok(output.reported_bytes()),
        Output::Symlink { target } => {
            symlink(target, path)?;
            Ok(output.reported_bytes())
        }
        Output::HardLink { in_file } => {
            fs::hard_link(in_dir.join(in_file), path)?;
            Ok(fs::symlink_metadata(path)?.len().max(1))
        }
        Output::Fifo => {
            mknodat(CWD, path, FileType::Fifo, Mode::from_raw_mode(0o644), 0)?;
            Ok(output.reported_bytes())
        }
        Output::Sparse { bytes } => {
            File::create_new(path)?.set_len(*bytes)?;
            Ok(output.reported_bytes())
        }
        Output::Directory => {
            fs::create_dir(path)?;
            Ok(output.reported_bytes())
        }
        Output::Swap { target, bytes, .. } => {
            fs::write(path, bytes)?;
            symlink(target, swap_partner(path))?;
            Ok(output.reported_bytes())
        }
    }
}
