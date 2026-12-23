//! The only unsafe code here: the libc calls the standard library does not wrap.

use std::io;
use std::os::fd::{AsRawFd, BorrowedFd};
use std::time::Duration;

/// No core dump, and no other process may read this one's memory.
pub(crate) fn disable_dumps() -> io::Result<()> {
    // SAFETY: PR_SET_DUMPABLE takes one integer argument; there are no pointers.
    done(unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) })
}

/// Makes this process the parent of every descendant whose own parent has ended.
pub(crate) fn become_subreaper() -> io::Result<()> {
    // SAFETY: PR_SET_CHILD_SUBREAPER takes one integer argument; there are no pointers.
    done(unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1) })
}

/// Kills a child of this process and waits for it.
pub(crate) fn end_child(pid: libc::pid_t) -> io::Result<()> {
    // SAFETY: `kill` takes two integers. The caller has not waited for this child, so the number is still its own.
    done(unsafe { libc::kill(pid, libc::SIGKILL) })?;
    // SAFETY: a null status is allowed and says that nobody wants it.
    if unsafe { libc::waitpid(pid, std::ptr::null_mut(), 0) } == pid {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// The process at the other end; 0 when it is outside of this one's PID namespace.
pub(crate) fn peer_of(socket: BorrowedFd<'_>) -> io::Result<libc::pid_t> {
    let mut peer = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut length = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: `peer` and `length` are valid for writes, and `length` is the size of `peer`.
    done(unsafe {
        libc::getsockopt(
            socket.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut peer).cast(),
            &raw mut length,
        )
    })?;
    Ok(peer.pid)
}

pub(crate) enum Limit {
    /// Processes and threads of the user the engine runs as; 0 lets it start none.
    Processes,
    /// Bytes of memory the process may write to, however it asks for them.
    Memory,
    OpenFiles,
    CoreDump,
    FileSize,
}

pub(crate) fn set_limit(limit: Limit, value: u64) -> io::Result<()> {
    let resource = match limit {
        Limit::Processes => libc::RLIMIT_NPROC,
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
