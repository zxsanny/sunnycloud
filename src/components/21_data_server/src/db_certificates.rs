//! The main database's TLS certificates a key bundle carries (AZ-4518, decision D25): the standby trusts exactly these
//! (`sslrootcert`), since libpq cannot pin a fingerprint. They are read from one folder each time a bundle is sealed, so a
//! certificate made or renewed after the API started reaches the next bundle: every `*.crt` file there, in name order
//! (`current.crt`, and `next.crt` while a renewal is under way). The folder holds certificates only; the private key
//! stays with the database.

use std::fs;
use std::io;
use std::path::PathBuf;

pub struct DatabaseCertificates {
    folder: Option<PathBuf>,
}

impl DatabaseCertificates {
    /// No certificates: bundles carry none (an installation whose database has no TLS yet).
    pub fn none() -> Self {
        DatabaseCertificates { folder: None }
    }

    /// The certificates in `folder`, read at each seal.
    pub fn in_folder(folder: PathBuf) -> Self {
        DatabaseCertificates {
            folder: Some(folder),
        }
    }

    /// Each certificate file's bytes, in file name order. A missing or unreadable folder is an error: a bundle without
    /// the certificate the database uses would leave the standby unable to connect.
    pub(crate) async fn read(&self) -> io::Result<Vec<Vec<u8>>> {
        let Some(folder) = self.folder.clone() else {
            return Ok(Vec::new());
        };
        tokio::task::spawn_blocking(move || {
            let mut paths = Vec::new();
            for entry in fs::read_dir(&folder)? {
                let path = entry?.path();
                if path.extension().is_some_and(|extension| extension == "crt") {
                    paths.push(path);
                }
            }
            paths.sort();
            paths.iter().map(fs::read).collect()
        })
        .await
        .map_err(io::Error::other)?
    }
}
