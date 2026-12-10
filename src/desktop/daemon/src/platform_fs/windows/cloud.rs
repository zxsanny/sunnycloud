//! Asks Windows whether a folder belongs to a cloud client. All of them register their folders with the same API
//! (Cloud Files), so no list of products is kept here.

use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Foundation::{
    ERROR_CLOUD_FILE_NOT_SUPPORTED, ERROR_CLOUD_FILE_NOT_UNDER_SYNC_ROOT, ERROR_FILE_NOT_FOUND,
    ERROR_PATH_NOT_FOUND,
};
use windows_sys::Win32::Storage::CloudFilters::{
    CF_SYNC_ROOT_BASIC_INFO, CF_SYNC_ROOT_INFO_BASIC, CfGetSyncRootInfoByPath,
};

use super::super::FsError;

pub(super) fn is_in_sync_root(path: &Path) -> Result<bool, FsError> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info = CF_SYNC_ROOT_BASIC_INFO::default();
    let mut written = 0;
    // SAFETY: the path ends with a zero, and the size passed is that of the struct the class asks for.
    let result = unsafe {
        CfGetSyncRootInfoByPath(
            wide.as_ptr(),
            CF_SYNC_ROOT_INFO_BASIC,
            (&raw mut info).cast::<c_void>(),
            size_of::<CF_SYNC_ROOT_BASIC_INFO>() as u32,
            &mut written,
        )
    };
    if result >= 0 {
        return Ok(true);
    }
    // An `HRESULT` keeps the code of Windows in its lower half.
    match result as u32 & 0xFFFF {
        code @ (ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => {
            Err(FsError::Io(io::Error::from_raw_os_error(code as i32)))
        }
        ERROR_CLOUD_FILE_NOT_UNDER_SYNC_ROOT | ERROR_CLOUD_FILE_NOT_SUPPORTED => Ok(false),
        code => {
            // Its placeholders are still told from files one by one.
            tracing::warn!(code, "Windows does not say whether a folder is in a cloud");
            Ok(false)
        }
    }
}
