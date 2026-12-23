//! Who belongs to which engine. An engine may leave processes behind that outlive it: they become children of the
//! supervisor and are ended.

use std::collections::BTreeSet;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, PoisonError};
use std::{fs, io};

use crate::sys::end_child;

/// The engines that run now.
#[derive(Clone, Default)]
pub(crate) struct Family(Arc<Mutex<BTreeSet<u32>>>);

impl Family {
    pub(crate) fn start(&self, command: &mut Command) -> io::Result<Child> {
        // Held over the start, so that nobody takes the new one for a stray.
        let mut engines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let child = command.spawn()?;
        engines.insert(child.id());
        Ok(child)
    }

    /// Ends the engine and everything any engine has left behind.
    pub(crate) fn end(&self, child: &mut Child) -> io::Result<()> {
        // One that has ended and was not waited for yet cannot be killed any more, and that is no error.
        child.kill()?;
        child.wait()?;
        let mut engines = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        engines.remove(&child.id());
        // The children of a stray become children of this process once it has ended.
        loop {
            let strays = strays(&engines)?;
            if strays.is_empty() {
                return Ok(());
            }
            for stray in strays {
                end_child(stray)?;
            }
        }
    }
}

fn strays(engines: &BTreeSet<u32>) -> io::Result<Vec<libc::pid_t>> {
    let own = libc::pid_t::try_from(std::process::id()).map_err(io::Error::other)?;
    let mut strays = Vec::new();
    for entry in fs::read_dir("/proc")? {
        let name = entry?.file_name();
        let Some(pid) = name.to_str().and_then(|name| name.parse().ok()) else {
            continue;
        };
        let is_engine = u32::try_from(pid).is_ok_and(|pid| engines.contains(&pid));
        if !is_engine && parent_of(pid) == Some(own) {
            strays.push(pid);
        }
    }
    Ok(strays)
}

/// Whether an engine, or something it started, is behind this process number.
pub(crate) fn is_descendant(mut pid: libc::pid_t) -> bool {
    let own = std::process::id();
    // From outside of this PID namespace, or its first process.
    while pid > 1 {
        if u32::try_from(pid) == Ok(own) {
            return true;
        }
        // One that cannot be looked at has ended, or hides.
        let Some(parent) = parent_of(pid) else {
            return true;
        };
        pid = parent;
    }
    false
}

fn parent_of(pid: libc::pid_t) -> Option<libc::pid_t> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name in brackets may hold anything, brackets too. The state follows it, then the parent.
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_ascii_whitespace().nth(1)?.parse().ok()
}
