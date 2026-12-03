//! What FD finds in a job's `in/source` when a job request arrives: the input file the supervisor fetched and
//! handed to the decoder (09 tests.md IT-09-7 (d) reads these facts from the record).

use std::fs::File;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use sc_ids::{BLOCK_SIZE, FileHasher};
use serde::Serialize;

/// The size, permission bits and group of the input file, and its file hash in lowercase hex: BLAKE3 per 2 MiB
/// block, rolled up as `revisions.content_hash` is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InputFacts {
    pub bytes: u64,
    pub mode: u32,
    pub gid: u32,
    pub hash: String,
}

/// Reads `path` once, a block at a time.
pub(crate) fn facts(path: &Path) -> io::Result<InputFacts> {
    let mut file = File::open(path)?;
    let meta = file.metadata()?;
    let mut hasher = FileHasher::new();
    let mut block = vec![0; BLOCK_SIZE];
    loop {
        let filled = fill(&mut file, &mut block)?;
        if filled == 0 {
            break;
        }
        hasher.update(&block[..filled]).map_err(io::Error::other)?;
        hasher.finish_block();
        if filled < BLOCK_SIZE {
            break;
        }
    }
    let (_, hash) = hasher.finish();
    Ok(InputFacts {
        bytes: meta.len(),
        mode: meta.mode() & 0o7777,
        gid: meta.gid(),
        hash: hash.to_string(),
    })
}

/// Reads until `block` is full or the file ends; the count read.
fn fill(file: &mut File, block: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < block.len() {
        match file.read(&mut block[filled..]) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(filled)
}
