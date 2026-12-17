//! What the phone remembers of a vault (owner decision D53): the opaque record of the vault core, one small file for each
//! server address and account. It holds no key. With it the core notices another vault, or an older copy of this one,
//! before the passphrase is used.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::server::AccountKey;

pub(crate) struct KnownRecords {
    directory: PathBuf,
}

impl KnownRecords {
    pub(crate) fn new(directory: &Path) -> Self {
        Self {
            directory: directory.join("known"),
        }
    }

    /// The address is text of the user and not a file name, so the name is a hash of it.
    fn file_of(&self, account: &AccountKey) -> PathBuf {
        let key = format!("{}\n{}", account.server_url, account.root);
        self.directory
            .join(sc_ids::hash_block(key.as_bytes()).to_string())
    }

    /// `None` when this phone has never opened the vault of `account`.
    pub(crate) fn read(&self, account: &AccountKey) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.file_of(account)) {
            Ok(record) => Ok(Some(record)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Replaces the record in one step: half a record would lock the person out of their vault.
    pub(crate) fn store(&self, account: &AccountKey, record: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        let file = self.file_of(account);
        let fresh = file.with_extension("new");
        let mut written = fs::File::create(&fresh)?;
        written.write_all(record)?;
        written.sync_all()?;
        fs::rename(fresh, file)
    }

    pub(crate) fn forget(&self, account: &AccountKey) -> io::Result<()> {
        match fs::remove_file(self.file_of(account)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}
