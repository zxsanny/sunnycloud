//! What the phone remembers of the vaults it has opened (owner decision D53; `vault_core_api.md`, What a device
//! remembers): for each the opaque record of the vault core, one small file. It holds no key. With it the core notices
//! another vault, or an older copy of this one, before the passphrase is used.
//!
//! An account can have several vaults (ADR-024). Each has a record under the id the server gave it, and that id is never
//! trusted alone: a vault without a record there is looked up by the id its own header carries. A vault in no record
//! opens without a question. A vault that somebody shares has a record of its own beside these (ADR-021).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use vault_core::KnownVault;

use crate::server::AccountKey;

/// Where a header has its vault id (`vault_format.md`): after the version (1 byte) and the counter (8 bytes).
const HEADER_VAULT_ID_AT: usize = 9;
const VAULT_ID_LEN: usize = 16;

/// Whether `record` can be read and is of the vault with this header.
fn of_same_vault(record: &[u8], header: &[u8]) -> Option<KnownVault> {
    let known = KnownVault::from_bytes(record).ok()?;
    let id = header.get(HEADER_VAULT_ID_AT..HEADER_VAULT_ID_AT + VAULT_ID_LEN)?;
    record.starts_with(id).then_some(known)
}

/// The place of one vault's record.
#[derive(Clone)]
pub(crate) struct RecordPlace {
    directory: PathBuf,
    /// The one record of a phone that knew one vault per account. It moves to its vault's own place.
    old: String,
    name: String,
    shared: bool,
}

/// What the phone knew of a vault before it was opened.
pub(crate) struct Remembered {
    /// The record to give to the core with the header. Bytes that are no record go to it too: the core refuses them.
    pub(crate) record: Option<Vec<u8>>,
    /// What is stored in the vault's own place now.
    own: Option<Vec<u8>>,
    /// The other records of the same vault: the next stored record takes their place.
    others: Vec<PathBuf>,
}

impl RecordPlace {
    /// `vault` is the server's id of the vault. The address is text of the user and not a file name, so the name is a
    /// hash of it.
    pub(crate) fn new(
        directory: &Path,
        account: &AccountKey,
        vault: uuid::Uuid,
        shared: bool,
    ) -> Self {
        let key = format!("{}\n{}", account.server_url, account.root);
        let old = sc_ids::hash_block(key.as_bytes()).to_string();
        let kind = if shared { "shared" } else { "own" };
        Self {
            directory: directory.join("known"),
            name: format!("{old}.{kind}.{vault}"),
            old,
            shared,
        }
    }

    pub(crate) fn read(&self, header: &[u8]) -> io::Result<Remembered> {
        let own = read(&self.directory.join(&self.name))?;
        let mut found = Remembered {
            record: own.clone(),
            own,
            others: Vec::new(),
        };
        let mut newest = match &found.record {
            // Another vault than the one of this place, or no record at all: the core refuses it.
            Some(record) => match of_same_vault(record, header) {
                Some(known) => Some(known.generation()),
                None => return Ok(found),
            },
            None => None,
        };
        // The server names the id of a shared vault, so only the person's own vaults are looked up by their header.
        if self.shared {
            return Ok(found);
        }
        for file in self.other_records()? {
            let Some(record) = read(&file)? else { continue };
            let Some(known) = of_same_vault(&record, header) else {
                continue;
            };
            if newest.is_none_or(|newest| known.generation() > newest) {
                newest = Some(known.generation());
                found.record = Some(record);
            }
            found.others.push(file);
        }
        Ok(found)
    }

    fn other_records(&self) -> io::Result<Vec<PathBuf>> {
        let listed = match fs::read_dir(&self.directory) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            listed => listed?,
        };
        let own = format!("{}.own.", self.old);
        let mut files = Vec::new();
        for entry in listed {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let record = name == self.old || (name.starts_with(&own) && !name.ends_with(".new"));
            if record && name != self.name {
                files.push(entry.path());
            }
        }
        Ok(files)
    }

    /// Keeps what the core gave out after it compared the header with `before`. Mostly nothing changes: a vault still
    /// opens on a phone with no space left.
    pub(crate) fn store(&self, record: &[u8], before: &Remembered) -> io::Result<()> {
        if before.own.as_deref() != Some(record) {
            self.write(record)?;
        }
        for file in &before.others {
            remove(file)?;
        }
        Ok(())
    }

    /// Keeps the record of a vault that was just made. A server that names it like a vault the phone knows does not make the
    /// phone forget that one.
    pub(crate) fn write_new(&self, record: &[u8]) -> io::Result<()> {
        if self.directory.join(&self.name).try_exists()? {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        self.write(record)
    }

    /// Replaces the record in one step: half a record would lock the person out of their vault.
    fn write(&self, record: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let fresh = self.directory.join(format!("{}.new", self.name));
        let mut written = fs::File::create(&fresh)?;
        written.write_all(record)?;
        written.sync_all()?;
        fs::rename(fresh, self.directory.join(&self.name))
    }
}

fn read(file: &Path) -> io::Result<Option<Vec<u8>>> {
    match fs::read(file) {
        Ok(record) => Ok(Some(record)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn remove(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
