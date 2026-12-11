//! One window per user: the second start brings the first window forward and ends.

#[cfg(unix)]
pub(super) use unix::Instance;
#[cfg(windows)]
pub(super) use windows::{Instance, to_the_front};

#[cfg(unix)]
mod unix {
    use std::fs::{self, DirBuilder, File, OpenOptions};
    use std::io;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    use rustix::fs::{FlockOperation, flock};

    const LOCK: &str = "settings.lock";
    const SOCKET: &str = "settings.sock";

    /// Holds the lock while it lives; the system frees it when the process ends in any way.
    pub struct Instance {
        _lock: File,
        listener: UnixListener,
    }

    impl Instance {
        /// `None`: there is a window already, and it was told to come forward.
        pub fn acquire() -> io::Result<Option<Self>> {
            let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
            let runtime = runtime.filter(|dir| dir.is_absolute()).ok_or_else(|| {
                let text = "XDG_RUNTIME_DIR is not set to an absolute path";
                io::Error::new(io::ErrorKind::NotFound, text)
            })?;
            Self::acquire_in(&runtime.join("sunnycloud"))
        }

        pub(super) fn acquire_in(dir: &Path) -> io::Result<Option<Self>> {
            DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
            let lock = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .mode(0o600)
                .open(dir.join(LOCK))?;
            let socket = dir.join(SOCKET);
            match flock(&lock, FlockOperation::NonBlockingLockExclusive) {
                Ok(()) => {}
                Err(rustix::io::Errno::WOULDBLOCK) => {
                    // The connection alone is the message. A window that is just closing does not answer.
                    UnixStream::connect(&socket)?;
                    return Ok(None);
                }
                Err(error) => return Err(error.into()),
            }
            // Left behind by a window that was killed.
            match fs::remove_file(&socket) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            let listener = UnixListener::bind(&socket)?;
            Ok(Some(Self {
                _lock: lock,
                listener,
            }))
        }

        /// Calls `act` on another thread for every later start.
        pub fn on_second_start(&self, act: impl Fn() + Send + 'static) {
            let started = self.listener.try_clone().and_then(|listener| {
                let name = "second-start".to_owned();
                std::thread::Builder::new().name(name).spawn(move || {
                    for start in listener.incoming() {
                        match start {
                            Ok(_) => act(),
                            Err(error) => {
                                tracing::warn!(%error, "a second start was not heard");
                                return;
                            }
                        }
                    }
                })
            });
            if let Err(error) = started {
                tracing::warn!(%error, "a second start will not bring this window forward");
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use std::sync::mpsc;
        use std::time::Duration;

        use super::*;

        #[test]
        fn the_second_start_calls_the_first_and_a_closed_window_frees_the_lock() {
            // Arrange
            let dir = std::env::temp_dir().join(format!("sc-settings-{}", std::process::id()));
            let first = Instance::acquire_in(&dir).expect("lock").expect("first");
            let (called, calls) = mpsc::channel();
            first.on_second_start(move || called.send(()).expect("the test waits"));

            // Act
            let second = Instance::acquire_in(&dir).expect("the first one answers");

            // Assert
            assert!(second.is_none());
            calls
                .recv_timeout(Duration::from_secs(5))
                .expect("the first window is called");
            drop(first);
            let third = Instance::acquire_in(&dir).expect("lock");
            assert!(
                third.is_some(),
                "the socket file left behind does not matter"
            );
            fs::remove_dir_all(&dir).expect("clean up");
        }
    }
}

#[cfg(windows)]
mod windows {
    use std::{io, ptr};

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::System::Threading::{
        CreateEventW, INFINITE, SetEvent, WaitForSingleObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        ASFW_ANY, AllowSetForegroundWindow, SetForegroundWindow,
    };

    /// An event with this name exists in the user's session as long as a window is open.
    const EVENT: &str = "Local\\sunnycloud-settings-second-start";

    pub struct Instance {
        /// Held open: the event is the sign that there is a window.
        _event: Event,
    }

    struct Event(HANDLE);

    // SAFETY: the handle names a kernel object, which any thread may use.
    unsafe impl Send for Event {}

    impl Drop for Event {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateEventW and is closed once.
            if unsafe { CloseHandle(self.0) } == 0 {
                tracing::error!(error = %io::Error::last_os_error(), "the window's lock was not freed");
            }
        }
    }

    impl Instance {
        /// `None`: there is a window already, and it was told to come forward.
        pub fn acquire() -> io::Result<Option<Self>> {
            let (event, existed) = open()?;
            if !existed {
                return Ok(Some(Self { _event: event }));
            }
            // SAFETY: plain calls; `event` is a valid event of this process. The user started this process, so it
            // may hand the right to come forward on.
            let told = unsafe {
                AllowSetForegroundWindow(ASFW_ANY);
                SetEvent(event.0)
            };
            if told == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(None)
        }

        /// Calls `act` on another thread for every later start.
        pub fn on_second_start(&self, act: impl Fn() + Send + 'static) {
            let started = open().and_then(|(event, _)| {
                let name = "second-start".to_owned();
                std::thread::Builder::new().name(name).spawn(move || {
                    let event = event;
                    // SAFETY: `event` lives as long as this thread.
                    while unsafe { WaitForSingleObject(event.0, INFINITE) } == WAIT_OBJECT_0 {
                        act();
                    }
                })
            });
            if let Err(error) = started {
                tracing::warn!(%error, "a second start will not bring this window forward");
            }
        }
    }

    /// The event, and whether it was there already. It resets itself for every wait that ends.
    fn open() -> io::Result<(Event, bool)> {
        let name: Vec<u16> = EVENT.encode_utf16().chain([0]).collect();
        // SAFETY: `name` ends with a NUL and outlives the call; no attributes are given.
        let (handle, error) = unsafe {
            let handle = CreateEventW(ptr::null(), 0, 0, name.as_ptr());
            (handle, GetLastError())
        };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok((Event(handle), error == ERROR_ALREADY_EXISTS))
    }

    pub fn to_the_front(window: &slint::WindowHandle) {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        if let RawWindowHandle::Win32(handle) = handle.as_raw() {
            // SAFETY: the window lives on this thread, so its handle is valid.
            if unsafe { SetForegroundWindow(handle.hwnd.get() as *mut _) } == 0 {
                tracing::info!("the window blinks in the task bar instead of coming forward");
            }
        }
    }
}
