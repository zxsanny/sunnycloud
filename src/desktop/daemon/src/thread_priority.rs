//! Low priority for the threads that read and hash files, so that the user's own programs go first.

/// For `on_thread_start` of the daemon's single-threaded runtime: that covers the blocking threads, where all
/// hashing runs. The main thread keeps its priority, because the browser it starts would inherit a lower one.
/// A refusal is logged and changes nothing else.
pub fn lower() {
    if let Err(error) = lower_this_thread() {
        tracing::warn!(%error, "file hashing runs at normal priority");
    }
}

/// On Linux a nice value belongs to the thread that sets it.
#[cfg(target_os = "linux")]
fn lower_this_thread() -> std::io::Result<()> {
    Ok(rustix::process::setpriority_process(None, 10)?)
}

/// macOS gives the thread less of the processor and of the disk in this class.
#[cfg(target_os = "macos")]
fn lower_this_thread() -> std::io::Result<()> {
    // SAFETY: changes the calling thread only and takes numbers.
    let code =
        unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0) };
    match code {
        0 => Ok(()),
        code => Err(std::io::Error::from_raw_os_error(code)),
    }
}

#[cfg(windows)]
fn lower_this_thread() -> std::io::Result<()> {
    use windows_sys::Win32::System::Threading::{
        GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST,
    };

    // SAFETY: the handle is the calling thread's own and needs no closing.
    if unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
