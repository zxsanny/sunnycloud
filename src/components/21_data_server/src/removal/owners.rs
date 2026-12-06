//! The owners files of one data server (D23): `<book root>/<data server id>/owners/<account id>`, one line per held
//! copy, `<blob id> <kind>` (`u` a user file, `d` a preview, thumbnail or transcode). The copy engine appends the line
//! before it offers a candidate to 04, so a held copy is never left without one; a line for a copy that then failed
//! is harmless. Readers take duplicate lines as one. The folder is owner-only (0700), each file 0600; a line is
//! appended and synced. A cut append can leave a partial last line: the next append starts on a new line, and a
//! reader passes over a line it cannot read (logged), so that copy counts as a user file of unknown account, which
//! only ever keeps it longer. Every call is blocking.

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use sc_observability::log_warn;
use uuid::Uuid;

use crate::owner_files;

const FOLDER: &str = "owners";

/// Whether a held copy is a user's file or one the media pipeline derived from it (AC-3 counts user files only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    User,
    Derived,
}

impl Kind {
    pub(crate) fn code(self) -> char {
        match self {
            Kind::User => 'u',
            Kind::Derived => 'd',
        }
    }

    pub(crate) fn from_code(code: &str) -> Option<Kind> {
        match code {
            "u" => Some(Kind::User),
            "d" => Some(Kind::Derived),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub(crate) struct Owners {
    folder: PathBuf,
}

impl Owners {
    pub(crate) fn new(book_root: &Path, data_server_id: Uuid) -> Self {
        Owners {
            folder: book_root.join(data_server_id.to_string()).join(FOLDER),
        }
    }

    /// Appends `<blob id> <kind>` to the account's file and syncs it (and the folder when the file is new).
    pub(crate) fn append(&self, account_id: Uuid, blob_id: Uuid, kind: Kind) -> io::Result<()> {
        owner_files::create_folder(&self.folder)?;
        let path = self.folder.join(account_id.to_string());
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .mode(0o600)
            .open(&path)?;
        let len = file.metadata()?.len();
        let mut line = String::with_capacity(40);
        if len > 0 {
            // A cut append left a partial line: start on a new one, so this line stays readable.
            let mut last = [0_u8; 1];
            file.seek(SeekFrom::Start(len - 1))?;
            file.read_exact(&mut last)?;
            if last[0] != b'\n' {
                line.push('\n');
            }
        }
        line.push_str(&format!("{blob_id} {}\n", kind.code()));
        file.write_all(line.as_bytes())?;
        file.sync_data()?;
        if len == 0 {
            owner_files::sync_folder(&self.folder)?;
        }
        Ok(())
    }

    /// The accounts that have an owners file; names that are not an account id (a temporary name) are left out.
    pub(crate) fn accounts(&self) -> io::Result<Vec<Uuid>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
        };
        let mut accounts = Vec::new();
        for entry in entries {
            let entry = entry?;
            if let Some(id) = entry.file_name().to_str().and_then(account_name) {
                accounts.push(id);
            }
        }
        accounts.sort();
        Ok(accounts)
    }

    /// The held copies listed for `account_id`, once each; an absent file lists none.
    pub(crate) fn read(&self, account_id: Uuid) -> io::Result<HashMap<Uuid, Kind>> {
        let Some(bytes) = owner_files::read(&self.folder, &account_id.to_string())? else {
            return Ok(HashMap::new());
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut copies = HashMap::new();
        let mut unreadable = false;
        for line in text.lines().filter(|line| !line.is_empty()) {
            match parse_line(line) {
                Some((blob_id, kind)) => merge(&mut copies, blob_id, kind),
                None => unreadable = true,
            }
        }
        if unreadable {
            log_warn!("owners line not read", account_id = account_id);
        }
        Ok(copies)
    }

    /// Every listed copy of every account with its kind.
    pub(crate) fn kinds(&self) -> io::Result<HashMap<Uuid, Kind>> {
        let mut kinds = HashMap::new();
        for account_id in self.accounts()? {
            for (blob_id, kind) in self.read(account_id)? {
                merge(&mut kinds, blob_id, kind);
            }
        }
        Ok(kinds)
    }

    /// Removes the account's file; an absent one is not an error.
    pub(crate) fn remove(&self, account_id: Uuid) -> io::Result<()> {
        match fs::metadata(&self.folder) {
            Ok(_) => owner_files::remove(&self.folder, &account_id.to_string()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// A file a pipeline derived from is never counted as a user file, whichever line came first.
fn merge(copies: &mut HashMap<Uuid, Kind>, blob_id: Uuid, kind: Kind) {
    let entry = copies.entry(blob_id).or_insert(kind);
    if kind == Kind::Derived {
        *entry = Kind::Derived;
    }
}

fn parse_line(line: &str) -> Option<(Uuid, Kind)> {
    let (id, kind) = line.split_once(' ')?;
    Some((Uuid::try_parse(id).ok()?, Kind::from_code(kind)?))
}

/// An account id in its canonical lowercase spelling.
fn account_name(name: &str) -> Option<Uuid> {
    let id = Uuid::try_parse(name).ok()?;
    let mut buffer = Uuid::encode_buffer();
    (id.hyphenated().encode_lower(&mut buffer) == name).then_some(id)
}
