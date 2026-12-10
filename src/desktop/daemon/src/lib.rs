//! Desktop sync daemon: sign-in and the device token in [`auth`], the local IPC server over `DaemonControl` lives in [`ipc`], file-system access in [`platform_fs`], the SQLite index in [`local_index`],
//! what changed on disk in [`local_changes`], sending it in [`pair_worker`], the server's changes in
//! [`change_applier`], the signed-update check and the `update-sign` tool in [`updater`].

pub mod auth;
pub mod change_applier;
pub mod delete_guard;
pub mod ipc;
pub mod local_changes;
pub mod local_index;
pub mod pair_worker;
pub mod platform_fs;
pub mod thread_priority;
pub mod updater;
