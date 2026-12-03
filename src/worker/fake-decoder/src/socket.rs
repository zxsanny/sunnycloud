//! The listening socket, set up the way the real decoder sets up its own (10 section 5): a stale socket that a
//! previous run left on the shared volume is replaced, any other file at the path is an error, and the group is set
//! before mode 0660 opens the socket to it. FD does this itself instead of linking the decoder: component 10 has no
//! public API, and 09 reaches it only over the socket.

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::{FileTypeExt, PermissionsExt, chown};
use std::os::unix::net::UnixListener;
use std::path::Path;

const SOCKET_MODE: u32 = 0o660;

/// A non-blocking listener on `path`.
pub(crate) fn bind(path: &Path, gid: Option<u32>) -> io::Result<UnixListener> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_socket() => fs::remove_file(path)?,
        Ok(_) => {
            return Err(io::Error::new(
                ErrorKind::AlreadyExists,
                format!("{} exists and is not a socket", path.display()),
            ));
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let listener = UnixListener::bind(path)?;
    if let Some(gid) = gid {
        chown(path, None, Some(gid))?;
    }
    fs::set_permissions(path, fs::Permissions::from_mode(SOCKET_MODE))?;
    listener.set_nonblocking(true)?;
    Ok(listener)
}
