//! The data server's key state folder: the bundle version it holds (`bundle_version`), the replication password it
//! uses (`replication_password`), the password of a received bundle waiting for the main server's "live"
//! (`replication_password.pending` with `pending_version`, D21) and the database certificate fingerprint
//! (`db_cert_fingerprint`). The folder is owner-only (0700 when created here), every file 0600; each file is written
//! to a temporary name, synced and renamed, then the folder is synced.
//!
//! Order on receive: `pending_version` is removed first, then the pending password and the fingerprint are written,
//! then `pending_version`, and `bundle_version` last. A cut before `pending_version` leaves no pending password to
//! confirm; a cut before `bundle_version` leaves the older version, so the next bundle is accepted again. Order on
//! promotion: the pending password is renamed over the live one, then `pending_version` is removed; a cut between
//! the two leaves a pending version without its file, which the next promotion of that version only clears.

use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;

use zeroize::Zeroizing;

const VERSION: &str = "bundle_version";
const PASSWORD: &str = "replication_password";
const PENDING_PASSWORD: &str = "replication_password.pending";
const PENDING_VERSION: &str = "pending_version";
const FINGERPRINT: &str = "db_cert_fingerprint";
const TEMP_SUFFIX: &str = ".tmp";

/// What a newly installed bundle leaves on disk.
pub(super) struct Received {
    pub version: i64,
    pub replication_password: Zeroizing<String>,
    pub db_cert_fingerprint: Option<Vec<u8>>,
}

/// The bundle version held, `None` before the first bundle. A file that is not a number is `InvalidData`.
pub(super) fn read_version(folder: &Path) -> io::Result<Option<i64>> {
    read_number(folder, VERSION)
}

/// The version whose password waits for "live", `None` when none waits.
pub(super) fn read_pending_version(folder: &Path) -> io::Result<Option<i64>> {
    read_number(folder, PENDING_VERSION)
}

/// Keeps a received bundle's password as pending and its fingerprint (removed when the bundle has none), then its
/// version. The live password is not touched.
pub(super) fn write_received(folder: &Path, received: &Received) -> io::Result<()> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)?;
    remove(folder, PENDING_VERSION)?;
    write_file(
        folder,
        PENDING_PASSWORD,
        received.replication_password.as_bytes(),
    )?;
    match &received.db_cert_fingerprint {
        Some(fingerprint) => write_file(folder, FINGERPRINT, fingerprint)?,
        None => remove(folder, FINGERPRINT)?,
    }
    let version = received.version.to_string();
    write_file(folder, PENDING_VERSION, version.as_bytes())?;
    write_file(folder, VERSION, version.as_bytes())
}

/// Makes the pending password of `version` the live one; false (nothing changes) when no password of `version`
/// waits.
pub(super) fn promote(folder: &Path, version: i64) -> io::Result<bool> {
    if read_pending_version(folder)? != Some(version) {
        return Ok(false);
    }
    match fs::rename(folder.join(PENDING_PASSWORD), folder.join(PASSWORD)) {
        Ok(()) => sync_folder(folder)?,
        // Promoted before a cut that kept `pending_version`.
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    remove(folder, PENDING_VERSION)?;
    Ok(true)
}

fn read_number(folder: &Path, name: &str) -> io::Result<Option<i64>> {
    match fs::read_to_string(folder.join(name)) {
        Ok(text) => text
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| io::Error::from(ErrorKind::InvalidData)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Removes `name` and syncs the folder; an absent file is not an error.
fn remove(folder: &Path, name: &str) -> io::Result<()> {
    match fs::remove_file(folder.join(name)) {
        Ok(()) => sync_folder(folder),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn write_file(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let temp = folder.join(format!("{name}{TEMP_SUFFIX}"));
    // A temporary file left by a cut write is removed, so the new one is created with the owner-only mode.
    match fs::remove_file(&temp) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, folder.join(name))?;
    sync_folder(folder)
}

fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}
