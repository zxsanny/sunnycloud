//! The lent folder: `files/<last two hex digits>/<id>` with `<id>.sum` beside it (SHA-256 of the whole file, in hex),
//! `parts/<id>` for a file on its way, and `token`. A file is in place only after it was written whole, read back for
//! its checksum and synced; a cut write leaves a part, which the next fetch continues.
//!
//! All calls block; the pass runs them on the blocking pool.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

use contracts::LentFile;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::owner_files;

const TOKEN: &str = "token";
const SUM: &str = "sum";
const READ_PIECE: usize = 256 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// Not held, or its bytes are not the ones that were written.
    #[error("the copy is missing or damaged")]
    Damaged,
    #[error("the lent folder cannot be used")]
    Io(#[from] io::Error),
}

pub struct LentStore {
    root: PathBuf,
    /// Every file in place with its length.
    held: Mutex<BTreeMap<Uuid, u64>>,
}

impl LentStore {
    /// Opens the lent folder, which must exist, and lists the files in place.
    pub fn open(root: &Path) -> io::Result<LentStore> {
        fs::metadata(root)?;
        owner_files::create_folder(&root.join("files"))?;
        owner_files::create_folder(&root.join("parts"))?;
        let mut held = BTreeMap::new();
        for shard in fs::read_dir(root.join("files"))? {
            let shard = shard?;
            if !shard.file_type()?.is_dir() {
                continue;
            }
            for entry in fs::read_dir(shard.path())? {
                let entry = entry?;
                if let Some(id) = id_of(&entry.file_name()) {
                    held.insert(id, entry.metadata()?.len());
                }
            }
        }
        Ok(LentStore {
            root: root.to_path_buf(),
            held: Mutex::new(held),
        })
    }

    pub fn token(&self) -> io::Result<Option<String>> {
        let bytes = owner_files::read(&self.root, TOKEN)?;
        bytes
            .map(|bytes| String::from_utf8(bytes).map_err(io::Error::other))
            .transpose()
    }

    pub fn keep_token(&self, token: &str) -> io::Result<()> {
        owner_files::write_file(&self.root, TOKEN, token.as_bytes())
    }

    pub fn held(&self) -> Vec<LentFile> {
        let held = self.lock();
        held.iter()
            .map(|(id, len)| LentFile {
                blob_id: *id,
                stored_len: *len,
            })
            .collect()
    }

    /// The first file after `after`, starting over at the end.
    pub fn next_after(&self, after: Option<Uuid>) -> Option<LentFile> {
        let held = self.lock();
        let next = match after {
            Some(after) => held
                .range((std::ops::Bound::Excluded(after), std::ops::Bound::Unbounded))
                .next()
                .or_else(|| held.iter().next()),
            None => held.iter().next(),
        };
        next.map(|(id, len)| LentFile {
            blob_id: *id,
            stored_len: *len,
        })
    }

    /// What the files in place and the parts take.
    pub fn used(&self) -> io::Result<u64> {
        let mut used: u64 = self.lock().values().sum();
        for part in fs::read_dir(self.root.join("parts"))? {
            used = used.saturating_add(part?.metadata()?.len());
        }
        Ok(used)
    }

    /// What the disk can still take, as the system counts it for this account.
    pub fn free(&self) -> io::Result<u64> {
        let disk = rustix::fs::statvfs(&self.root)?;
        Ok(disk.f_bavail.saturating_mul(disk.f_frsize))
    }

    /// How many bytes of `id` have arrived.
    pub fn part_len(&self, id: Uuid) -> io::Result<u64> {
        match fs::metadata(self.part(id)) {
            Ok(metadata) => Ok(metadata.len()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
            Err(error) => Err(error),
        }
    }

    /// Writes `bytes` at `offset`, which cuts whatever an earlier attempt left behind it.
    pub fn write_part(&self, id: Uuid, offset: u64, bytes: &[u8]) -> io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(self.part(id))?;
        file.set_len(offset)?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)
    }

    pub fn sync_part(&self, id: Uuid) -> io::Result<()> {
        File::open(self.part(id))?.sync_all()
    }

    pub fn drop_part(&self, id: Uuid) -> io::Result<()> {
        owner_files::remove(&self.root.join("parts"), &id.to_string())
    }

    /// Puts a part that arrived whole in place of any older copy.
    pub fn install(&self, id: Uuid) -> io::Result<()> {
        let part = self.part(id);
        let mut sum = Sha256::new();
        let len = read_whole(&part, |piece| sum.update(piece))?;
        File::open(&part)?.sync_all()?;
        let folder = self.folder(id);
        self.drop_copy(id)?;
        owner_files::create_folder(&folder)?;
        owner_files::write_file(
            &folder,
            &format!("{id}.{SUM}"),
            hex(&sum.finalize()).as_bytes(),
        )?;
        fs::rename(&part, folder.join(id.to_string()))?;
        owner_files::sync_folder(&folder)?;
        self.lock().insert(id, len);
        Ok(())
    }

    /// HMAC-SHA-256 under `key` over the whole file, given only when the bytes are the ones that were written.
    pub fn answer(&self, id: Uuid, key: &[u8; 32]) -> Result<[u8; 32], StoreError> {
        let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key)
            .map_err(|error| StoreError::Io(io::Error::other(error)))?;
        self.read_checked(id, |piece| mac.update(piece))?;
        Ok(mac.finalize().into_bytes().into())
    }

    /// `len` bytes of the copy from `offset`.
    pub fn read_at(&self, id: Uuid, offset: u64, len: u64) -> io::Result<Vec<u8>> {
        let mut file = File::open(self.folder(id).join(id.to_string()))?;
        file.seek(SeekFrom::Start(offset))?;
        let len = usize::try_from(len).map_err(io::Error::other)?;
        let mut bytes = vec![0_u8; len];
        file.read_exact(&mut bytes)?;
        Ok(bytes)
    }

    /// [`LentStore::read_at`] of a file in place, for the main server; `None` when it is not held or shorter.
    pub fn read_held(&self, id: Uuid, offset: u64, len: u64) -> io::Result<Option<Vec<u8>>> {
        let held = self.lock().get(&id).copied();
        let end = offset.checked_add(len);
        if held.is_none() || end.is_none() || end > held {
            return Ok(None);
        }
        self.read_at(id, offset, len).map(Some)
    }

    /// Reads the whole file against its own checksum.
    pub fn check(&self, id: Uuid) -> Result<(), StoreError> {
        self.read_checked(id, |_| {})
    }

    fn read_checked(&self, id: Uuid, mut each: impl FnMut(&[u8])) -> Result<(), StoreError> {
        let folder = self.folder(id);
        let mut sum = Sha256::new();
        let read = read_whole(&folder.join(id.to_string()), |piece| {
            sum.update(piece);
            each(piece);
        });
        match read {
            Ok(_) => {}
            Err(error) if is_damage(&error) => return Err(StoreError::Damaged),
            Err(error) => return Err(error.into()),
        }
        let written = owner_files::read(&folder, &format!("{id}.{SUM}"))?;
        if written.as_deref() == Some(hex(&sum.finalize()).as_bytes()) {
            Ok(())
        } else {
            Err(StoreError::Damaged)
        }
    }

    /// Erases the copy, its checksum and its part; what is not there counts as erased.
    pub fn erase(&self, id: Uuid) -> io::Result<()> {
        self.drop_part(id)?;
        self.drop_copy(id)
    }

    /// Erases the file in place, not its part.
    pub fn drop_copy(&self, id: Uuid) -> io::Result<()> {
        let folder = self.folder(id);
        if folder.try_exists()? {
            owner_files::remove(&folder, &id.to_string())?;
            owner_files::remove(&folder, &format!("{id}.{SUM}"))?;
        }
        self.lock().remove(&id);
        Ok(())
    }

    /// Erases every copy and part. The token stays until the server knows ([`LentStore::forget_token`]).
    pub fn erase_everything(&self) -> io::Result<()> {
        for folder in ["files", "parts"] {
            let folder = self.root.join(folder);
            fs::remove_dir_all(&folder)?;
            owner_files::create_folder(&folder)?;
        }
        owner_files::sync_folder(&self.root)?;
        self.lock().clear();
        Ok(())
    }

    pub fn forget_token(&self) -> io::Result<()> {
        owner_files::remove(&self.root, TOKEN)
    }

    fn part(&self, id: Uuid) -> PathBuf {
        self.root.join("parts").join(id.to_string())
    }

    fn folder(&self, id: Uuid) -> PathBuf {
        let last = id.as_bytes()[15];
        self.root.join("files").join(format!("{last:02x}"))
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<Uuid, u64>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A sector the disk cannot read is a damaged copy, not a broken folder.
fn is_damage(error: &io::Error) -> bool {
    error.kind() == ErrorKind::NotFound
        || error.raw_os_error() == Some(rustix::io::Errno::IO.raw_os_error())
}

fn id_of(name: &std::ffi::OsStr) -> Option<Uuid> {
    let name = name.to_str()?;
    let id = Uuid::parse_str(name).ok()?;
    (id.to_string() == name).then_some(id)
}

fn read_whole(path: &Path, mut each: impl FnMut(&[u8])) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let mut piece = vec![0_u8; READ_PIECE];
    let mut total = 0;
    loop {
        let read = match file.read(&mut piece) {
            Ok(0) => return Ok(total),
            Ok(read) => read,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        total += read as u64;
        each(&piece[..read]);
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
