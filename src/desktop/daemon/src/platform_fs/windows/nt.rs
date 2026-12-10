//! The unsafe floor of the Windows file layer: opens relative to a directory handle, and reads and renames by
//! handle. Nothing here takes a path except [`open_root`] (the user-chosen sync root).

use std::ffi::c_void;
use std::io;
use std::mem::{offset_of, size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_CREATE, FILE_INFORMATION_CLASS, FILE_LINK_INFORMATION, FILE_OPEN, FILE_OPEN_REPARSE_POINT,
    FILE_RENAME_IGNORE_READONLY_ATTRIBUTE, FILE_RENAME_INFORMATION, FILE_RENAME_POSIX_SEMANTICS,
    FILE_RENAME_REPLACE_IF_EXISTS, FILE_SYNCHRONOUS_IO_NONALERT, FileLinkInformation,
    FileRenameInformation, FileRenameInformationEx, NTCREATEFILE_CREATE_DISPOSITION,
    NTCREATEFILE_CREATE_OPTIONS, NtCreateFile, NtSetInformationFile,
};
use windows_sys::Win32::Foundation::{
    ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_LOCK_VIOLATION, ERROR_NO_MORE_FILES,
    ERROR_NOT_SUPPORTED, ERROR_SHARING_VIOLATION, GetLastError, NTSTATUS, OBJ_CASE_INSENSITIVE,
    RtlNtStatusToDosError, STATUS_ACCESS_DENIED, STATUS_CANNOT_DELETE, STATUS_DELETE_PENDING,
    STATUS_FILE_LOCK_CONFLICT, STATUS_NAME_TOO_LONG, STATUS_OBJECT_NAME_INVALID,
    STATUS_SHARING_VIOLATION, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_TAG_INFO,
    FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
    FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_EXTD_DIR_INFO, FILE_INFO_BY_HANDLE_CLASS,
    FILE_LIST_DIRECTORY, FILE_NAME_NORMALIZED, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE,
    FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_TRAVERSE, FileAttributeTagInfo,
    FileDispositionInfo, FileDispositionInfoEx, FileIdExtdDirectoryInfo,
    FileIdExtdDirectoryRestartInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
    GetFinalPathNameByHandleW, OPEN_EXISTING, SYNCHRONIZE, SetFileInformationByHandle,
    VOLUME_NAME_DOS,
};
use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;
use windows_sys::Win32::System::WindowsProgramming::FILE_OPEN_NO_RECALL;

use super::super::FsError;

pub(super) const SHARE_ALL: FILE_SHARE_MODE =
    FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
/// While a handle without delete sharing is open, nobody can rename or remove the directory it names.
pub(super) const SHARE_PINNED: FILE_SHARE_MODE = FILE_SHARE_READ | FILE_SHARE_WRITE;
pub(super) const DIR_ACCESS: u32 =
    FILE_LIST_DIRECTORY | FILE_TRAVERSE | FILE_READ_ATTRIBUTES | SYNCHRONIZE;
pub(super) const INSPECT_ACCESS: u32 = FILE_READ_ATTRIBUTES | SYNCHRONIZE;

/// 100 ns intervals between 1601-01-01 and the Unix epoch.
const EPOCH_OFFSET: i64 = 116_444_736_000_000_000;
const LISTING_BUFFER: usize = 64 * 1024;

/// `options` must never hold `FILE_OPEN_FOR_BACKUP_INTENT`: for an administrator it skips the file's
/// permissions and reads a file that another program holds exclusively.
#[derive(Clone, Copy, Debug)]
pub(super) struct Opening {
    pub access: u32,
    pub share: FILE_SHARE_MODE,
    pub create_new: bool,
    pub options: NTCREATEFILE_CREATE_OPTIONS,
}

impl Opening {
    /// Opens what the name itself is: a link is opened as the link and nothing is recalled from the cloud.
    pub(super) fn existing(access: u32, share: FILE_SHARE_MODE) -> Self {
        Self {
            access,
            share,
            create_new: false,
            options: FILE_OPEN_REPARSE_POINT | FILE_OPEN_NO_RECALL,
        }
    }
}

/// Opens one component relative to `dir`; an empty `name` opens `dir`'s own object again, whatever it is
/// called by now. The caller passes a single validated component, so nothing in it can climb or branch.
pub(super) fn open_at(
    dir: BorrowedHandle<'_>,
    name: &str,
    how: Opening,
) -> Result<OwnedHandle, FsError> {
    let mut wide: Vec<u16> = name.encode_utf16().collect();
    let bytes = u16::try_from(wide.len() * 2).map_err(|_| FsError::NameNotRepresentable)?;
    let object_name = UNICODE_STRING {
        Length: bytes,
        MaximumLength: bytes,
        Buffer: wide.as_mut_ptr(),
    };
    let attributes = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: dir.as_raw_handle(),
        ObjectName: &object_name,
        Attributes: OBJ_CASE_INSENSITIVE,
        SecurityDescriptor: null(),
        SecurityQualityOfService: null(),
    };
    let disposition: NTCREATEFILE_CREATE_DISPOSITION = if how.create_new {
        FILE_CREATE
    } else {
        FILE_OPEN
    };
    let mut handle = null_mut();
    // SAFETY: every pointer is to a live local; `attributes` and the name it points to outlive the call.
    unsafe {
        let mut status: IO_STATUS_BLOCK = zeroed();
        check(NtCreateFile(
            &mut handle,
            how.access,
            &attributes,
            &mut status,
            null(),
            FILE_ATTRIBUTE_NORMAL,
            how.share,
            disposition,
            how.options | FILE_SYNCHRONOUS_IO_NONALERT,
            null(),
            0,
        ))?;
        Ok(OwnedHandle::from_raw_handle(handle))
    }
}

/// `path` may go through links: the user chose it.
pub(super) fn open_root(path: &Path) -> Result<OwnedHandle, FsError> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call; the handle is checked before it is owned.
    unsafe {
        let handle = CreateFileW(
            wide.as_ptr(),
            DIR_ACCESS,
            SHARE_ALL,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            null_mut(),
        );
        if handle.is_null() || handle as isize == -1 {
            return Err(last_error());
        }
        Ok(OwnedHandle::from_raw_handle(handle))
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Info {
    pub attributes: u32,
    pub reparse_tag: u32,
    pub size: u64,
    pub mtime_ns: i64,
    pub volume: u64,
    pub index: u64,
}

pub(super) fn info(handle: BorrowedHandle<'_>) -> Result<Info, FsError> {
    // SAFETY: both structs are plain data of the size passed, and the handle is open.
    unsafe {
        let mut tag: FILE_ATTRIBUTE_TAG_INFO = zeroed();
        let mut data: BY_HANDLE_FILE_INFORMATION = zeroed();
        if GetFileInformationByHandleEx(
            handle.as_raw_handle(),
            FileAttributeTagInfo,
            (&raw mut tag).cast::<c_void>(),
            size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        ) == 0
            || GetFileInformationByHandle(handle.as_raw_handle(), &mut data) == 0
        {
            return Err(last_error());
        }
        let wide = |high: u32, low: u32| (u64::from(high) << 32) | u64::from(low);
        let written = data.ftLastWriteTime;
        Ok(Info {
            attributes: tag.FileAttributes,
            reparse_tag: tag.ReparseTag,
            size: wide(data.nFileSizeHigh, data.nFileSizeLow),
            mtime_ns: unix_ns(wide(written.dwHighDateTime, written.dwLowDateTime) as i64),
            volume: u64::from(data.dwVolumeSerialNumber),
            index: wide(data.nFileIndexHigh, data.nFileIndexLow),
        })
    }
}

/// Saturates outside the `i64` nanosecond range.
fn unix_ns(filetime: i64) -> i64 {
    filetime.saturating_sub(EPOCH_OFFSET).saturating_mul(100)
}

pub(super) struct Listed {
    /// `None` when the name holds a lone surrogate.
    pub name: Option<String>,
    pub info: Info,
}

/// Every entry of the directory with its size, time, attributes and file id, read from the directory alone:
/// no entry is opened. `dir` must be a handle of its own, because the listing position lives in it.
pub(super) fn list(dir: BorrowedHandle<'_>) -> Result<Vec<Listed>, FsError> {
    let volume = info(dir)?.volume;
    let mut buffer = vec![0u64; LISTING_BUFFER / size_of::<u64>()];
    let mut out = Vec::new();
    let mut class = FileIdExtdDirectoryRestartInfo;
    loop {
        // SAFETY: the buffer is 8-byte aligned, as FILE_ID_EXTD_DIR_INFO needs, and its real size is passed.
        let filled = unsafe {
            GetFileInformationByHandleEx(
                dir.as_raw_handle(),
                class,
                buffer.as_mut_ptr().cast::<c_void>(),
                LISTING_BUFFER as u32,
            )
        };
        if filled == 0 {
            // SAFETY: reads the calling thread's last error only.
            return match unsafe { GetLastError() } {
                ERROR_NO_MORE_FILES => Ok(out),
                _ => Err(last_error()),
            };
        }
        class = FileIdExtdDirectoryInfo;
        let mut at = buffer.as_ptr().cast::<u8>();
        loop {
            // SAFETY: the kernel wrote a chain of entries into the buffer; `at` is on one of them, the name
            // length is the entry's own, and the chain ends with a zero offset.
            let next = unsafe {
                let entry = at.cast::<FILE_ID_EXTD_DIR_INFO>();
                let name = std::slice::from_raw_parts(
                    (&raw const (*entry).FileName).cast::<u16>(),
                    (*entry).FileNameLength as usize / 2,
                );
                if name != [u16::from(b'.')] && name != [u16::from(b'.'); 2] {
                    let id = (*entry).FileId.Identifier;
                    out.push(Listed {
                        name: String::from_utf16(name).ok(),
                        info: Info {
                            attributes: (*entry).FileAttributes,
                            reparse_tag: (*entry).ReparsePointTag,
                            size: (*entry).EndOfFile as u64,
                            mtime_ns: unix_ns((*entry).LastWriteTime),
                            volume,
                            // NTFS ids are 64 bits wide; the upper half is zero there.
                            index: u64::from_le_bytes([
                                id[0], id[1], id[2], id[3], id[4], id[5], id[6], id[7],
                            ]),
                        },
                    });
                }
                (*entry).NextEntryOffset as usize
            };
            if next == 0 {
                break;
            }
            // SAFETY: `next` is the kernel's offset to the following entry in the same buffer.
            at = unsafe { at.add(next) };
        }
    }
}

/// A network share does not know the requests with POSIX semantics.
fn is_unsupported(e: &FsError) -> bool {
    let FsError::Io(e) = e else {
        return false;
    };
    matches!(
        e.raw_os_error().map(i32::cast_unsigned),
        Some(ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED | ERROR_INVALID_FUNCTION)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Existing {
    Replace,
    Keep,
}

/// Renames the open `file` to `name` in `dir`. A file already there is replaced in one step, also while
/// others read it, or kept, and then the rename fails with `AlreadyExists`.
pub(super) fn rename(
    file: BorrowedHandle<'_>,
    dir: BorrowedHandle<'_>,
    name: &str,
    existing: Existing,
) -> Result<(), FsError> {
    let flags = match existing {
        Existing::Replace => {
            FILE_RENAME_REPLACE_IF_EXISTS
                | FILE_RENAME_POSIX_SEMANTICS
                | FILE_RENAME_IGNORE_READONLY_ATTRIBUTE
        }
        // POSIX semantics are about replacing. Without it they only do harm: once a cloud client's filter is on the
        // volume, a file or folder cannot get its own name in another spelling.
        Existing::Keep => 0,
    };
    match give_name(file, dir, name, FileRenameInformationEx, flags) {
        // The older request reads the replace flag as its boolean and ignores the rest.
        Err(e) if is_unsupported(&e) => {
            let replace = flags & FILE_RENAME_REPLACE_IF_EXISTS;
            give_name(file, dir, name, FileRenameInformation, replace)
        }
        other => other,
    }
}

/// Gives the open `file` a second name in `dir`.
pub(super) fn link(
    file: BorrowedHandle<'_>,
    dir: BorrowedHandle<'_>,
    name: &str,
) -> Result<(), FsError> {
    give_name(file, dir, name, FileLinkInformation, 0)
}

/// Rename and link requests have one layout.
const _: () = assert!(
    size_of::<FILE_LINK_INFORMATION>() == size_of::<FILE_RENAME_INFORMATION>()
        && offset_of!(FILE_LINK_INFORMATION, FileName)
            == offset_of!(FILE_RENAME_INFORMATION, FileName)
        && offset_of!(FILE_LINK_INFORMATION, RootDirectory)
            == offset_of!(FILE_RENAME_INFORMATION, RootDirectory)
);

fn give_name(
    file: BorrowedHandle<'_>,
    dir: BorrowedHandle<'_>,
    name: &str,
    class: FILE_INFORMATION_CLASS,
    flags: u32,
) -> Result<(), FsError> {
    let wide: Vec<u16> = name.encode_utf16().collect();
    let name_at = offset_of!(FILE_RENAME_INFORMATION, FileName);
    let length = (name_at + wide.len() * 2).max(size_of::<FILE_RENAME_INFORMATION>());
    let mut buffer = vec![0u64; length.div_ceil(size_of::<u64>())];
    // SAFETY: the buffer is 8-byte aligned and holds the struct plus the whole name; both handles are open.
    unsafe {
        let request = buffer.as_mut_ptr().cast::<FILE_RENAME_INFORMATION>();
        (*request).Anonymous.Flags = flags;
        (*request).RootDirectory = dir.as_raw_handle();
        (*request).FileNameLength = (wide.len() * 2) as u32;
        std::ptr::copy_nonoverlapping(
            wide.as_ptr(),
            buffer.as_mut_ptr().cast::<u8>().add(name_at).cast::<u16>(),
            wide.len(),
        );
        let mut status: IO_STATUS_BLOCK = zeroed();
        check(NtSetInformationFile(
            file.as_raw_handle(),
            &mut status,
            buffer.as_ptr().cast::<c_void>(),
            length as u32,
            class,
        ))
    }
}

/// The `\\?\` path the object has right now.
pub(super) fn final_path(handle: BorrowedHandle<'_>) -> Result<PathBuf, FsError> {
    let mut buffer = vec![0u16; 1024];
    loop {
        // SAFETY: the buffer's real length is passed and the handle is open.
        let length = unsafe {
            GetFinalPathNameByHandleW(
                handle.as_raw_handle(),
                buffer.as_mut_ptr(),
                buffer.len() as u32,
                FILE_NAME_NORMALIZED | VOLUME_NAME_DOS,
            )
        } as usize;
        if length == 0 {
            return Err(last_error());
        }
        if length < buffer.len() {
            use std::os::windows::ffi::OsStringExt;
            return Ok(std::ffi::OsString::from_wide(&buffer[..length]).into());
        }
        buffer.resize(length + 1, 0);
    }
}

fn last_error() -> FsError {
    map_io(io::Error::last_os_error())
}

pub(super) fn map_io(e: io::Error) -> FsError {
    match e.raw_os_error().map(i32::cast_unsigned) {
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => FsError::Locked,
        _ if e.kind() == io::ErrorKind::PermissionDenied => FsError::PermissionDenied,
        _ => FsError::Io(e),
    }
}

fn check(status: NTSTATUS) -> Result<(), FsError> {
    match status {
        s if s >= 0 => Ok(()),
        STATUS_SHARING_VIOLATION | STATUS_FILE_LOCK_CONFLICT => Err(FsError::Locked),
        STATUS_ACCESS_DENIED | STATUS_CANNOT_DELETE => Err(FsError::PermissionDenied),
        STATUS_OBJECT_NAME_INVALID | STATUS_NAME_TOO_LONG => Err(FsError::NameNotRepresentable),
        STATUS_DELETE_PENDING => Err(FsError::Io(io::ErrorKind::NotFound.into())),
        // SAFETY: a pure table lookup.
        other => {
            Err(FsError::Io(io::Error::from_raw_os_error(
                unsafe { RtlNtStatusToDosError(other) } as i32,
            )))
        }
    }
}

/// Removes the name the handle was opened by, wherever it was renamed to since; the file goes with its
/// last name. Needs `DELETE` access on the handle.
pub(super) fn delete(file: BorrowedHandle<'_>) -> Result<(), FsError> {
    let posix = FILE_DISPOSITION_INFO_EX {
        Flags: FILE_DISPOSITION_FLAG_DELETE
            | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
            | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
    };
    match set_info(file, FileDispositionInfoEx, &posix) {
        Err(e) if is_unsupported(&e) => {
            let plain = FILE_DISPOSITION_INFO { DeleteFile: true };
            set_info(file, FileDispositionInfo, &plain)
        }
        other => other,
    }
}

/// `T` must be the plain-data struct that `class` names.
fn set_info<T>(
    file: BorrowedHandle<'_>,
    class: FILE_INFO_BY_HANDLE_CLASS,
    request: &T,
) -> Result<(), FsError> {
    // SAFETY: `request` is valid for the size passed, and the handle is open.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            class,
            std::ptr::from_ref(request).cast::<c_void>(),
            size_of::<T>() as u32,
        )
    };
    if done == 0 { Err(last_error()) } else { Ok(()) }
}
