//! Desktop sync daemon. [`runtime`] puts the parts together: sign-in and the device token in [`auth`], what the
//! settings window and the tray can ask for in [`control`], the local IPC server over it in [`ipc`], file-system
//! access in [`platform_fs`], the SQLite index in [`local_index`], what runs for each pair in [`pairs`], what changed
//! on disk in [`local_changes`], sending it in [`pair_worker`], the server's changes in [`change_applier`], the
//! comparison of a pair with the whole server folder in [`first_sync`], the loop that reads the feed for all pairs in
//! [`feed_loop`], the signed-update check and the `update-sign` tool in [`updater`], the icon near the clock in
//! [`tray`], the start at sign-in in [`autostart`].

pub mod auth;
pub mod autostart;
pub mod change_applier;
pub mod control;
pub mod delete_guard;
pub mod feed_loop;
pub mod first_sync;
pub mod ipc;
pub mod launch;
pub mod local_changes;
pub mod local_index;
mod locked;
#[cfg(target_os = "macos")]
mod main_thread;
pub mod pair_worker;
pub mod pairs;
pub mod platform_fs;
pub mod runtime;
pub mod thread_priority;
pub mod tray;
pub mod updater;
#[cfg(windows)]
mod windows_com;
