//! The suite's data: DS-09 (`test-data.md`: 5 GiB, dense, incompressible, a 64-byte plaintext marker every
//! 1 MiB) written once under `e2e-results/data/sync-core/`, seeded sources made on demand (2 GiB uploads, the
//! DS-01 subset, the DS-23 sizes), the host traits the cases need, and the process's resident memory.
//!
//! Content is position-addressable (SplitMix64 of the word index), so any block of any source can be made or
//! checked without the rest. `test-data.md` names `gen_bigfile.py` and `gen_tree.py`, which the repository
//! does not have; these generators follow the data-set rows instead.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use bytes::Bytes;
use sc_ids::{FileHash, Hash32, hash_block, rollup};
use serde_json::{Value, json};
use sync_core::{FileIdentity, FileSource, HashedFile, ProgressSink};

pub const BLOCK: u64 = sc_ids::BLOCK_SIZE as u64;
const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;
pub const DS09_SIZE: u64 = 5 * 1024 * 1024 * 1024;
const DS09_SEED: u64 = 0x0D50_9000_0000_0009;
const DS09_NAME: &str = "ds-09-big-file-5g.bin";
const MARKER_EVERY: u64 = 1024 * 1024;
const MARKER_LEN: usize = 64;
const MARKER: &str = "SUNNYCLOUD-MARKER-ds09v1";
/// Blocks generated per round of DS-09: 64 MiB in memory at a time.
const ROUND_BLOCKS: u64 = 32;

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn word(seed: u64, index: u64) -> [u8; 8] {
    mix(seed.wrapping_add(index.wrapping_add(1).wrapping_mul(GOLDEN))).to_le_bytes()
}

/// The bytes `offset..offset + out.len()` of the stream of `seed`.
pub fn fill(seed: u64, offset: u64, out: &mut [u8]) {
    let mut index = offset / 8;
    let skip = usize::try_from(offset % 8).unwrap_or(0);
    let mut pos = 0;
    if skip != 0 {
        let bytes = word(seed, index);
        let n = (8 - skip).min(out.len());
        out[..n].copy_from_slice(&bytes[skip..skip + n]);
        pos = n;
        index += 1;
    }
    let mut chunks = out[pos..].chunks_exact_mut(8);
    for chunk in &mut chunks {
        chunk.copy_from_slice(&word(seed, index));
        index += 1;
    }
    let rest = chunks.into_remainder();
    if !rest.is_empty() {
        let bytes = word(seed, index);
        let n = rest.len();
        rest.copy_from_slice(&bytes[..n]);
    }
}

pub fn seeded_bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut out = vec![0; len];
    fill(seed, 0, &mut out);
    out
}

fn threads() -> u64 {
    std::thread::available_parallelism()
        .map(|n| n.get() as u64)
        .unwrap_or(4)
        .min(8)
}

/// The block hashes and file hash of a seeded source, hashed on all cores (the test's own oracle).
pub fn hashed_seeded(seed: u64, len: u64) -> HashedFile {
    let blocks = len.div_ceil(BLOCK);
    let workers = threads();
    let mut hashes = vec![Hash32::from_bytes([0; 32]); usize::try_from(blocks).unwrap_or(0)];
    std::thread::scope(|scope| {
        let parts: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    let mut found = Vec::new();
                    let mut buffer = vec![0; sc_ids::BLOCK_SIZE];
                    let mut block = worker;
                    while block < blocks {
                        let start = block * BLOCK;
                        let n = usize::try_from(BLOCK.min(len - start)).unwrap_or(0);
                        fill(seed, start, &mut buffer[..n]);
                        found.push((block, hash_block(&buffer[..n])));
                        block += workers;
                    }
                    found
                })
            })
            .collect();
        for part in parts {
            for (block, hash) in part.join().expect("hashing thread") {
                hashes[usize::try_from(block).unwrap_or(0)] = hash;
            }
        }
    });
    HashedFile {
        file_hash: rollup(&hashes),
        block_hashes: hashes,
    }
}

/// A file of `len` bytes of the stream of `seed`, made on every read.
pub struct SeededSource {
    seed: u64,
    len: u64,
}

impl SeededSource {
    pub fn new(seed: u64, len: u64) -> Arc<Self> {
        Arc::new(Self { seed, len })
    }
}

impl FileSource for SeededSource {
    fn len(&self) -> io::Result<u64> {
        Ok(self.len)
    }

    fn read_at(&self, offset: u64, len: u32) -> io::Result<Bytes> {
        let end = offset.saturating_add(u64::from(len)).min(self.len);
        let mut out = vec![0; usize::try_from(end.saturating_sub(offset)).unwrap_or(0)];
        fill(self.seed, offset, &mut out);
        Ok(Bytes::from(out))
    }

    fn identity(&self) -> io::Result<FileIdentity> {
        Ok(FileIdentity {
            size: self.len,
            mtime_ns: i64::try_from(self.seed % 1_000_000_007).unwrap_or(0)
                + 1_700_000_000_000_000_000,
        })
    }
}

/// A file on disk read with `pread`: no lock, no buffer kept between reads.
pub struct DiskFile {
    file: File,
    path: PathBuf,
}

impl DiskFile {
    pub fn open(path: &Path) -> Arc<Self> {
        let file = File::open(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Arc::new(Self {
            file,
            path: path.to_owned(),
        })
    }
}

impl FileSource for DiskFile {
    fn len(&self) -> io::Result<u64> {
        Ok(self.file.metadata()?.len())
    }

    fn read_at(&self, offset: u64, len: u32) -> io::Result<Bytes> {
        let size = self.file.metadata()?.len();
        let end = offset.saturating_add(u64::from(len)).min(size);
        let mut out = vec![0; usize::try_from(end.saturating_sub(offset)).unwrap_or(0)];
        self.file.read_exact_at(&mut out, offset)?;
        Ok(Bytes::from(out))
    }

    fn identity(&self) -> io::Result<FileIdentity> {
        let meta = std::fs::metadata(&self.path)?;
        let modified = meta
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidData))?;
        Ok(FileIdentity {
            size: meta.len(),
            mtime_ns: i64::try_from(modified.as_nanos()).unwrap_or(i64::MAX),
        })
    }
}

/// DS-09 as the cases read it: the file, its size, and the hashes made while it was written.
pub struct Ds09 {
    pub path: PathBuf,
    pub size: u64,
    pub file_hash: FileHash,
    pub hashed: HashedFile,
}

fn ds09_dir(results: &Path) -> PathBuf {
    results.join("data").join("sync-core")
}

fn ds09_block(block: u64, buffer: &mut [u8]) {
    fill(DS09_SEED, block * BLOCK, buffer);
    let mut marker = [b'.'; MARKER_LEN];
    marker[..MARKER.len()].copy_from_slice(MARKER.as_bytes());
    for at in (0..buffer.len()).step_by(usize::try_from(MARKER_EVERY).unwrap_or(usize::MAX)) {
        let end = (at + MARKER_LEN).min(buffer.len());
        buffer[at..end].copy_from_slice(&marker[..end - at]);
    }
}

/// Writes DS-09 and its manifest once; a file whose manifest matches is kept. Returns the manifest.
pub fn ds09_prepare(results: &Path) -> Value {
    let dir = ds09_dir(results);
    std::fs::create_dir_all(&dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display()));
    let path = dir.join(DS09_NAME);
    let manifest_path = dir.join(format!("{DS09_NAME}.manifest.json"));
    let blocks_path = dir.join(format!("{DS09_NAME}.blocks"));
    if let (Ok(text), Ok(meta)) = (
        std::fs::read_to_string(&manifest_path),
        std::fs::metadata(&path),
    ) && let Ok(manifest) = serde_json::from_str::<Value>(&text)
        && manifest["size"] == DS09_SIZE
        && manifest["seed"] == DS09_SEED
        && meta.len() == DS09_SIZE
    {
        return manifest;
    }
    let started = Instant::now();
    let blocks = DS09_SIZE / BLOCK;
    let workers = threads();
    let mut out = BufWriter::with_capacity(
        8 * 1024 * 1024,
        File::create(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    );
    let mut hashes = Vec::with_capacity(usize::try_from(blocks).unwrap_or(0));
    let mut first = 0;
    while first < blocks {
        let last = (first + ROUND_BLOCKS).min(blocks);
        let made: Mutex<Vec<(u64, Vec<u8>, Hash32)>> = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for worker in 0..workers {
                let made = &made;
                scope.spawn(move || {
                    let mut block = first + worker;
                    while block < last {
                        let mut buffer = vec![0; sc_ids::BLOCK_SIZE];
                        ds09_block(block, &mut buffer);
                        let hash = hash_block(&buffer);
                        made.lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push((block, buffer, hash));
                        block += workers;
                    }
                });
            }
        });
        let mut made = made.into_inner().unwrap_or_else(PoisonError::into_inner);
        made.sort_by_key(|(block, _, _)| *block);
        for (_, buffer, hash) in made {
            out.write_all(&buffer).expect("DS-09 write");
            hashes.push(hash);
        }
        first = last;
    }
    out.flush().expect("DS-09 flush");
    let raw: Vec<u8> = hashes
        .iter()
        .flat_map(|hash| hash.as_bytes().to_vec())
        .collect();
    std::fs::write(&blocks_path, raw).expect("DS-09 block hashes");
    let manifest = json!({
        "size": DS09_SIZE,
        "seed": DS09_SEED,
        "marker": MARKER,
        "file_hash": rollup(&hashes).to_string(),
        "generated_ms": started.elapsed().as_millis() as u64,
    });
    std::fs::write(&manifest_path, manifest.to_string()).expect("DS-09 manifest");
    manifest
}

/// DS-09 as `ds09_prepare` left it; the driver runs that case first.
pub fn ds09(results: &Path) -> Ds09 {
    let dir = ds09_dir(results);
    let path = dir.join(DS09_NAME);
    let manifest: Value = std::fs::read_to_string(dir.join(format!("{DS09_NAME}.manifest.json")))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .expect("DS-09 is prepared (case prepare_ds_09 runs first)");
    let raw = std::fs::read(dir.join(format!("{DS09_NAME}.blocks"))).expect("DS-09 block hashes");
    let block_hashes: Vec<Hash32> = raw
        .chunks_exact(32)
        .map(|chunk| Hash32::from_bytes(chunk.try_into().expect("32-byte chunk")))
        .collect();
    let file_hash = rollup(&block_hashes);
    assert_eq!(
        Value::from(file_hash.to_string()),
        manifest["file_hash"],
        "DS-09 block hashes match the manifest"
    );
    Ds09 {
        path,
        size: manifest["size"].as_u64().expect("manifest size"),
        file_hash,
        hashed: HashedFile {
            file_hash,
            block_hashes,
        },
    }
}

/// Progress that is not watched.
pub struct NullProgress;

impl ProgressSink for NullProgress {
    fn on_progress(&self, _done: u64, _total: u64) {}
}

/// The instant the acknowledged bytes reached the file size: the last block's 204.
pub struct AckClock {
    total: u64,
    done_at: Mutex<Option<Instant>>,
}

impl AckClock {
    pub fn new(total: u64) -> Arc<Self> {
        Arc::new(Self {
            total,
            done_at: Mutex::new(None),
        })
    }

    pub fn last_ack(&self) -> Option<Instant> {
        *self.done_at.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl ProgressSink for AckClock {
    fn on_progress(&self, done: u64, _total: u64) {
        if done >= self.total {
            let mut at = self.done_at.lock().unwrap_or_else(PoisonError::into_inner);
            at.get_or_insert_with(Instant::now);
        }
    }
}

/// The resident set size of this process (`VmRSS` of `/proc/self/status`), in bytes.
pub fn rss_bytes() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").expect("/proc/self/status");
    status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| {
            rest.trim()
                .trim_end_matches("kB")
                .trim()
                .parse::<u64>()
                .ok()
        })
        .map(|kib| kib * 1024)
        .expect("VmRSS line")
}
