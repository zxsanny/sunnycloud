//! The only unsafe code here: the libc calls the standard library does not wrap.

use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::time::Duration;

/// No core dump, and no other process may read this one's memory.
pub(crate) fn disable_dumps() -> io::Result<()> {
    // SAFETY: PR_SET_DUMPABLE takes one integer argument; there are no pointers.
    done(unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) })
}

pub(crate) enum Limit {
    /// Bytes of memory the process may write to, however it asks for them.
    Memory,
    OpenFiles,
    CoreDump,
    FileSize,
}

pub(crate) fn set_limit(limit: Limit, value: u64) -> io::Result<()> {
    let resource = match limit {
        Limit::Memory => libc::RLIMIT_DATA,
        Limit::OpenFiles => libc::RLIMIT_NOFILE,
        Limit::CoreDump => libc::RLIMIT_CORE,
        Limit::FileSize => libc::RLIMIT_FSIZE,
    };
    let limit = libc::rlimit {
        rlim_cur: value,
        rlim_max: value,
    };
    // SAFETY: `limit` is a valid `rlimit` that outlives the call.
    done(unsafe { libc::setrlimit(resource, &limit) })
}

/// Bytes of memory the process uses now; `None` when it has ended.
pub(crate) fn memory_of(pid: u32) -> Option<u64> {
    let pages = std::fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let resident: u64 = pages.split(' ').nth(1)?.parse().ok()?;
    // SAFETY: `sysconf` takes one integer and has no pointers.
    let page = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
    resident.checked_mul(page)
}

/// Waits up to `wait` for the other side of `socket` to close it.
pub(crate) fn hung_up(socket: BorrowedFd<'_>, wait: Duration) -> io::Result<bool> {
    let mut asked = libc::pollfd {
        fd: socket.as_raw_fd(),
        events: libc::POLLRDHUP,
        revents: 0,
    };
    let wait = libc::c_int::try_from(wait.as_millis()).unwrap_or(libc::c_int::MAX);
    // SAFETY: `asked` is one valid `pollfd` that outlives the call, and the descriptor is borrowed for its length.
    match unsafe { libc::poll(&mut asked, 1, wait) } {
        0 => Ok(false),
        1.. => Ok(true),
        _ => match io::Error::last_os_error() {
            error if error.kind() == io::ErrorKind::Interrupted => Ok(false),
            error => Err(error),
        },
    }
}

fn done(result: libc::c_int) -> io::Result<()> {
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}
