//! The data server's key state folder, one per enrolment (`<state root>/<data server id>`): the bundle version it
//! holds (`bundle_version`), the replication password it uses (`replication_password`), the password of a received
//! bundle waiting for the main server's "live" (`replication_password.pending` with `pending_version`, D21), the
//! replication login and slot names (`replication_login`, `replication_slot`, D26) and the database's TLS certificates the standby trusts (`db_certificates.pem`, all of them concatenated, D25). The folder is owner-only (0700 when created here), every
//! file 0600; each file is written to a temporary name, synced and renamed, then the folder is synced.
//!
//! Order on receive: `pending_version` is removed first, then the pending password, the names and the certificates are written,
//! then `pending_version`, and `bundle_version` last. A cut before `pending_version` leaves no pending password to
//! confirm; a cut before `bundle_version` leaves the older version, so the next bundle is accepted again. Order on
//! promotion: the pending password is renamed over the live one, then `pending_version` is removed; a cut between
//! the two leaves a pending version without its file, which the next promotion of that version only clears.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use contracts::ReplicationLogin;
use zeroize::Zeroizing;

use crate::owner_files::{create_folder, remove, sync_folder, write_file};

const VERSION: &str = "bundle_version";
const PASSWORD: &str = "replication_password";
const PENDING_PASSWORD: &str = "replication_password.pending";
const PENDING_VERSION: &str = "pending_version";
const LOGIN: &str = "replication_login";
const SLOT: &str = "replication_slot";
const CERTIFICATES: &str = "db_certificates.pem";
/// What enrolments made before D25 kept; removed at the next bundle.
const OLD_FINGERPRINT: &str = "db_cert_fingerprint";

/// What a newly installed bundle leaves on disk.
pub(super) struct Received {
    pub version: i64,
    pub replication_password: Zeroizing<String>,
    pub replication_login: Option<ReplicationLogin>,
    pub db_certificates: Vec<Vec<u8>>,
}

/// The certificates one after another, each ending with a newline, so the next one's BEGIN line starts a line of its
/// own even when a certificate file had no final newline (libpq reads the file as `sslrootcert`).
fn pem_bundle(certificates: &[Vec<u8>]) -> Vec<u8> {
    let mut bundle = Vec::new();
    for certificate in certificates {
        bundle.extend_from_slice(certificate);
        if !certificate.ends_with(b"\n") {
            bundle.push(b'\n');
        }
    }
    bundle
}

/// The bundle version held, `None` before the first bundle. A file that is not a number is `InvalidData`.
pub(super) fn read_version(folder: &Path) -> io::Result<Option<i64>> {
    read_number(folder, VERSION)
}

/// The version whose password waits for "live", `None` when none waits.
pub(super) fn read_pending_version(folder: &Path) -> io::Result<Option<i64>> {
    read_number(folder, PENDING_VERSION)
}

/// Keeps a received bundle's password as pending, its replication names and its certificates (each removed when the
/// bundle has none), then its
/// version. The live password is not touched.
pub(super) fn write_received(folder: &Path, received: &Received) -> io::Result<()> {
    create_folder(folder)?;
    remove(folder, PENDING_VERSION)?;
    write_file(
        folder,
        PENDING_PASSWORD,
        received.replication_password.as_bytes(),
    )?;
    match &received.replication_login {
        Some(login) => {
            write_file(folder, LOGIN, login.login_name.as_bytes())?;
            write_file(folder, SLOT, login.slot_name.as_bytes())?;
        }
        None => {
            remove(folder, LOGIN)?;
            remove(folder, SLOT)?;
        }
    }
    if received.db_certificates.is_empty() {
        remove(folder, CERTIFICATES)?;
    } else {
        write_file(folder, CERTIFICATES, &pem_bundle(&received.db_certificates))?;
    }
    remove(folder, OLD_FINGERPRINT)?;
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

/// The secrets a takeover needs that the folder lacks or holds empty: the live replication password, the replication
/// login and slot names.
pub(super) fn missing_secrets(folder: &Path) -> io::Result<Vec<&'static str>> {
    let mut missing = Vec::new();
    for name in [PASSWORD, LOGIN, SLOT] {
        match fs::metadata(folder.join(name)) {
            Ok(found) if found.len() > 0 => {}
            Ok(_) => missing.push(name),
            Err(error) if error.kind() == ErrorKind::NotFound => missing.push(name),
            Err(error) => return Err(error),
        }
    }
    Ok(missing)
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
