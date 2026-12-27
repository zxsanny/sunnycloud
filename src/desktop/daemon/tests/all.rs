//! Every integration test of this crate in one program: one link instead of 12. A new file in `tests/` is added here
//! (`scripts/ci/check-test-programs.sh` fails when one is missing). A test of its own program needs a `[[test]]` entry.

mod platform_fs_inspect;
mod platform_fs_macos;
mod platform_fs_names;
mod platform_fs_rename;
mod platform_fs_replace;
mod platform_fs_swapper;
mod platform_fs_trash;
mod platform_fs_windows;
mod platform_fs_windows_cloud;
mod platform_fs_windows_trash;
mod support;
mod token_keyring;
mod token_store_support;
mod update_sign;
#[cfg(windows)]
#[path = "support/windows.rs"]
mod windows;
