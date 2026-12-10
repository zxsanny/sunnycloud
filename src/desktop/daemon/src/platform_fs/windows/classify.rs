//! What a file's attributes and reparse tag say about it, without opening its data.

use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
    FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_ATTRIBUTE_REPARSE_POINT,
};
use windows_sys::Win32::System::SystemServices::IO_REPARSE_TAG_MOUNT_POINT;

use super::super::{EntryKind, FileId, FileStat};
use super::nt::Info;

/// Set in the tag of every reparse point that stands for another name: junction, symlink, mount point.
const NAME_SURROGATE: u32 = 0x2000_0000;
const TAG_AF_UNIX: u32 = 0x8000_0023;
const TAG_LX_FIFO: u32 = 0x8000_0024;
const TAG_LX_CHR: u32 = 0x8000_0025;
const TAG_LX_BLK: u32 = 0x8000_0026;
const TAG_APP_EXEC_LINK: u32 = 0x8000_001B;

const NOT_ON_DISK: u32 =
    FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

impl Info {
    pub(super) fn is_dir(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_DIRECTORY != 0
    }

    pub(super) fn is_reparse_point(&self) -> bool {
        self.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    /// Leads somewhere else. A cloud folder is a reparse point too, but it is the folder itself.
    pub(super) fn is_link(&self) -> bool {
        self.is_reparse_point() && self.reparse_tag & NAME_SURROGATE != 0
    }

    pub(super) fn is_placeholder(&self) -> bool {
        self.attributes & NOT_ON_DISK != 0
    }

    pub(super) fn kind(&self) -> EntryKind {
        if self.is_link() {
            return match self.reparse_tag {
                IO_REPARSE_TAG_MOUNT_POINT => EntryKind::Junction,
                _ => EntryKind::Symlink,
            };
        }
        if self.is_placeholder() {
            return EntryKind::Placeholder;
        }
        if self.is_reparse_point() {
            match self.reparse_tag {
                TAG_AF_UNIX => return EntryKind::Socket,
                TAG_LX_FIFO => return EntryKind::Fifo,
                TAG_LX_CHR | TAG_LX_BLK => return EntryKind::Device,
                TAG_APP_EXEC_LINK => return EntryKind::Other,
                _ => {}
            }
        }
        if self.is_dir() {
            EntryKind::Dir
        } else {
            EntryKind::File
        }
    }

    pub(super) fn stat(&self) -> FileStat {
        FileStat {
            kind: self.kind(),
            size: self.size,
            mtime_ns: self.mtime_ns,
            id: FileId {
                volume: self.volume,
                index: self.index,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_ARCHIVE, FILE_ATTRIBUTE_SPARSE_FILE,
    };

    use super::*;

    const REPARSE: u32 = FILE_ATTRIBUTE_REPARSE_POINT;
    const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY;
    const TAG_SYMLINK: u32 = 0xA000_000C;
    const TAG_LX_SYMLINK: u32 = 0xA000_001D;
    const TAG_CLOUD: u32 = 0x9000_001A;
    const TAG_CLOUD_6: u32 = 0x9000_601A;

    fn info(attributes: u32, reparse_tag: u32) -> Info {
        Info {
            attributes,
            reparse_tag,
            size: 0,
            mtime_ns: 0,
            volume: 1,
            index: 1,
        }
    }

    #[test]
    fn links_are_links_and_cloud_entries_are_what_they_hold() {
        for (attributes, tag, expected) in [
            (FILE_ATTRIBUTE_ARCHIVE, 0, EntryKind::File),
            (DIR, 0, EntryKind::Dir),
            (
                DIR | REPARSE,
                IO_REPARSE_TAG_MOUNT_POINT,
                EntryKind::Junction,
            ),
            (DIR | REPARSE, TAG_SYMLINK, EntryKind::Symlink),
            (REPARSE, TAG_SYMLINK, EntryKind::Symlink),
            (REPARSE, TAG_LX_SYMLINK, EntryKind::Symlink),
            (DIR | REPARSE, TAG_CLOUD_6, EntryKind::Dir),
            (REPARSE, TAG_CLOUD, EntryKind::File),
            (REPARSE, TAG_AF_UNIX, EntryKind::Socket),
            (REPARSE, TAG_LX_FIFO, EntryKind::Fifo),
            (REPARSE, TAG_LX_CHR, EntryKind::Device),
            (REPARSE, TAG_APP_EXEC_LINK, EntryKind::Other),
            // A tag without the attribute is the extended-attribute size of an ordinary file.
            (
                FILE_ATTRIBUTE_ARCHIVE,
                IO_REPARSE_TAG_MOUNT_POINT,
                EntryKind::File,
            ),
        ] {
            // Act
            let kind = info(attributes, tag).kind();

            // Assert
            assert_eq!(kind, expected, "attributes {attributes:#x}, tag {tag:#x}");
        }
    }

    #[test]
    fn each_not_on_disk_attribute_alone_makes_a_placeholder() {
        for (attributes, expected) in [
            (FILE_ATTRIBUTE_OFFLINE, true),
            (FILE_ATTRIBUTE_RECALL_ON_OPEN, true),
            (REPARSE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, true),
            (DIR | FILE_ATTRIBUTE_RECALL_ON_OPEN, true),
            (REPARSE | FILE_ATTRIBUTE_SPARSE_FILE, false),
            (FILE_ATTRIBUTE_ARCHIVE, false),
        ] {
            // Act
            let placeholder = info(attributes, TAG_CLOUD).kind() == EntryKind::Placeholder;

            // Assert
            assert_eq!(placeholder, expected, "attributes {attributes:#x}");
        }
    }
}
