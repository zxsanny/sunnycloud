#![cfg(windows)]

//! Files that are only in a cloud, made with the Windows API the cloud clients use. No cloud client runs, so a
//! read of their content could only fail, and Windows itself says afterwards whether anything was downloaded.

use std::ffi::c_void;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::Path;

use sunnycloud_daemon::platform_fs::windows::WindowsFs;
use sunnycloud_daemon::platform_fs::{EntryKind, FsError, PlatformFs};
use windows_sys::Win32::Storage::CloudFilters::*;
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
};

/// A folder registered the way a cloud client does it; unregistered at the end.
struct CloudFolder(Vec<u16>);

impl Drop for CloudFolder {
    fn drop(&mut self) {
        // SAFETY: the path ends with a zero.
        unsafe { CfUnregisterSyncRoot(self.0.as_ptr()) };
    }
}

fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn register(root: &Path) -> CloudFolder {
    let path = wide(root.as_os_str());
    let (name, version) = (wide("SunnyCloud test".as_ref()), wide("1".as_ref()));
    let mut registration = CF_SYNC_REGISTRATION {
        StructSize: size_of::<CF_SYNC_REGISTRATION>() as u32,
        ProviderName: name.as_ptr(),
        ProviderVersion: version.as_ptr(),
        ..Default::default()
    };
    registration.ProviderId.data1 = 0x5C_5C_5C_5C;
    let mut policies = CF_SYNC_POLICIES {
        StructSize: size_of::<CF_SYNC_POLICIES>() as u32,
        ..Default::default()
    };
    policies.Hydration.Primary = CF_HYDRATION_POLICY_FULL;
    policies.Population.Primary = CF_POPULATION_POLICY_ALWAYS_FULL;
    // SAFETY: every pointer outlives the call.
    let result = unsafe {
        CfRegisterSyncRoot(
            path.as_ptr(),
            &registration,
            &policies,
            CF_REGISTER_FLAG_NONE,
        )
    };
    assert!(result >= 0, "CfRegisterSyncRoot: {result:#x}");
    CloudFolder(path)
}

fn add_placeholder(folder: &CloudFolder, name: &str, size: i64) {
    let (file_name, identity) = (wide(name.as_ref()), [1u8]);
    let mut placeholder = CF_PLACEHOLDER_CREATE_INFO {
        RelativeFileName: file_name.as_ptr(),
        FileIdentity: identity.as_ptr().cast::<c_void>(),
        FileIdentityLength: 1,
        Flags: CF_PLACEHOLDER_CREATE_FLAG_MARK_IN_SYNC,
        ..Default::default()
    };
    placeholder.FsMetadata.FileSize = size;
    placeholder.FsMetadata.BasicInfo.FileAttributes = FILE_ATTRIBUTE_NORMAL;
    let mut made = 0;
    // SAFETY: one placeholder is passed, and every pointer outlives the call.
    let result = unsafe {
        CfCreatePlaceholders(
            folder.0.as_ptr(),
            &mut placeholder,
            1,
            CF_CREATE_FLAG_NONE,
            &mut made,
        )
    };
    assert!(
        result >= 0 && made == 1,
        "CfCreatePlaceholders: {result:#x}"
    );
}

#[test]
fn a_name_can_change_only_its_case_on_a_disk_with_a_cloud_folder() {
    // Arrange
    let tmp = tempfile::tempdir().expect("temp dir");
    let cloud = tmp.path().join("cloud");
    fs::create_dir(&cloud).expect("cloud");
    let _folder = register(&cloud);
    fs::write(tmp.path().join("File"), b"x").expect("file");
    fs::create_dir(tmp.path().join("Folder")).expect("folder");
    let dir = WindowsFs.open_root(tmp.path()).expect("root");

    // Act
    for (from, to) in [("File", "file"), ("Folder", "folder")] {
        WindowsFs.rename_new(&dir, from, to).expect(to);
    }

    // Assert
    let listing = WindowsFs.walk(&dir).expect("walk");
    let mut names: Vec<_> = listing.entries.into_iter().map(|e| e.name).collect();
    names.sort();
    assert_eq!(names, ["cloud", "file", "folder"]);
}

#[test]
fn a_file_that_is_only_in_the_cloud_is_recognised_and_stays_there() {
    // Arrange
    let tmp = tempfile::tempdir().expect("temp dir");
    let (cloud, plain) = (tmp.path().join("cloud"), tmp.path().join("plain"));
    fs::create_dir(&cloud).expect("cloud");
    fs::create_dir(&plain).expect("plain");
    let folder = register(&cloud);
    add_placeholder(&folder, "evicted", 4096);
    fs::write(cloud.join("here"), b"content").expect("file");
    let dir = WindowsFs.open_root(&cloud).expect("root");

    // Act
    let managed = [&cloud, &plain].map(|path| WindowsFs.is_cloud_managed(path).expect("asked"));
    let mut listed: Vec<_> = WindowsFs
        .walk(&dir)
        .expect("walk")
        .entries
        .into_iter()
        .map(|entry| (entry.name, entry.stat.kind))
        .collect();
    listed.sort_by(|a, b| a.0.cmp(&b.0));
    let stat = WindowsFs.stat_no_follow(&dir, "evicted").expect("stat");
    let opened = WindowsFs.open_for_read(&dir, "evicted");
    let attributes = fs::symlink_metadata(cloud.join("evicted"))
        .expect("metadata")
        .file_attributes();

    // Assert
    assert_eq!(managed, [true, false]);
    assert_eq!(
        listed,
        [
            ("evicted".to_owned(), EntryKind::Placeholder),
            ("here".to_owned(), EntryKind::File)
        ]
    );
    assert_eq!((stat.kind, stat.size), (EntryKind::Placeholder, 4096));
    assert!(matches!(opened, Err(FsError::Placeholder)), "{opened:?}");
    assert_ne!(
        attributes & FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        0,
        "still evicted"
    );
}
