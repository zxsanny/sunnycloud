//! A Google Drive listing as entries of the folder import's plan (AZ-4723), with no I/O. Each chosen root becomes a
//! folder of the target (the whole Drive puts the top of "My Drive" at the target itself); files others shared with
//! the person go under [`SHARED_FOLDER`] when the person asked for them. Google Docs, Sheets, Slides and Drawings
//! become `.docx`, `.xlsx`, `.pptx` and `.png` files; every other Google type, a shortcut and a file whose owner
//! blocks downloads is an entry the plan skips with its reason.

use std::collections::{HashMap, HashSet};

use contracts::{DriveImportChoices, SourceEntry, SourceKind, SourcePath};
use sc_clock::Timestamp;

/// The folder of the target that holds the files shared with the person.
pub(crate) const SHARED_FOLDER: &str = "Shared with me";

/// The name of a skipped entry for a chosen folder the Drive no longer has: its name is not known any more.
const MISSING_FOLDER: &str = "Google Drive folder";
const MISSING_REASON: &str = "the folder is no longer in your Google Drive";

const GOOGLE_TYPE: &str = "application/vnd.google-apps.";
pub(super) const FOLDER: &str = "application/vnd.google-apps.folder";
const SHORTCUT: &str = "application/vnd.google-apps.shortcut";

/// One item of `files.list`, as far as the plan needs it. Trashed items are not listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveItem {
    pub id: String,
    pub name: String,
    pub mime_type: String,
    /// The first parent; `None` for an item whose parent the person cannot see (shared with them alone).
    pub parent: Option<String>,
    /// Bytes; for a Google type the size Google counts, not the size of its export.
    pub size: Option<u64>,
    pub md5: Option<String>,
    pub modified: Timestamp,
    pub owned_by_me: bool,
    pub can_download: bool,
}

/// The format a Google type is copied in, through `files.export`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    Docx,
    Xlsx,
    Pptx,
    Png,
}

impl Export {
    pub(crate) fn of(mime_type: &str) -> Option<Export> {
        match mime_type.strip_prefix(GOOGLE_TYPE)? {
            "document" => Some(Export::Docx),
            "spreadsheet" => Some(Export::Xlsx),
            "presentation" => Some(Export::Pptx),
            "drawing" => Some(Export::Png),
            _ => None,
        }
    }

    /// The `mimeType` asked of `files.export`.
    pub(crate) fn mime_type(self) -> &'static str {
        match self {
            Export::Docx => {
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            }
            Export::Xlsx => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Export::Pptx => {
                "application/vnd.openxmlformats-officedocument.presentationml.presentation"
            }
            Export::Png => "image/png",
        }
    }

    pub(crate) fn extension(self) -> &'static str {
        match self {
            Export::Docx => "docx",
            Export::Xlsx => "xlsx",
            Export::Pptx => "pptx",
            Export::Png => "png",
        }
    }

    /// The name of the copy: the Google name with the extension, unless it ends with it already.
    pub(crate) fn file_name(self, name: &str) -> String {
        let extension = self.extension();
        let ends_with = name
            .rsplit_once('.')
            .is_some_and(|(_, last)| last.eq_ignore_ascii_case(extension));
        if ends_with {
            name.to_owned()
        } else {
            format!("{name}.{extension}")
        }
    }
}

/// What the copy of a planned file needs from Google, and what the next run compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DriveFile {
    pub id: String,
    pub export: Option<Export>,
    pub md5: Option<String>,
    pub drive_size: Option<u64>,
    pub modified: Timestamp,
    /// Where it sits in Drive, recorded with the copy: a later move is followed only when Drive moved it (AZ-4724).
    pub parent: Option<String>,
    pub name: String,
}

/// A Drive folder of the run, for its folder map (AZ-4724): a chosen root, the Drive's root and a top folder shared
/// with the person have no parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DriveFolder {
    pub path: SourcePath,
    pub id: String,
    pub parent: Option<String>,
    pub name: String,
}

/// The entries in the order the plan needs (a folder before its content) and the Drive file of each file entry.
#[derive(Debug, Default)]
pub(crate) struct DriveEntries {
    pub entries: Vec<SourceEntry>,
    pub files: HashMap<SourcePath, DriveFile>,
    pub folders: Vec<DriveFolder>,
}

pub(super) enum Kind {
    Folder,
    File(Option<Export>),
    Shortcut,
    Refused(String),
}

pub(super) fn kind(item: &DriveItem) -> Kind {
    if item.mime_type == FOLDER {
        return Kind::Folder;
    }
    if item.mime_type == SHORTCUT {
        return Kind::Shortcut;
    }
    let export = Export::of(&item.mime_type);
    if export.is_none()
        && let Some(google) = item.mime_type.strip_prefix(GOOGLE_TYPE)
    {
        return Kind::Refused(format!("{} cannot be exported", google_type_name(google)));
    }
    if !item.can_download {
        return Kind::Refused("the owner does not allow downloads".to_owned());
    }
    Kind::File(export)
}

fn google_type_name(google: &str) -> String {
    match google {
        "form" => "a Google Form".to_owned(),
        "site" => "a Google Site".to_owned(),
        "map" => "a Google My Maps map".to_owned(),
        "jam" => "a Jamboard".to_owned(),
        "script" => "an Apps Script project".to_owned(),
        "vid" => "a Google Vids video".to_owned(),
        "fusiontable" => "a Fusion Table".to_owned(),
        other => format!("a Google file of type `{other}`"),
    }
}

/// The entries of `items` for `choices`. `root` is the id of the person's "My Drive".
pub(crate) fn drive_entries(
    items: &[DriveItem],
    root: &str,
    choices: &DriveImportChoices,
) -> DriveEntries {
    let ids: HashSet<&str> = items.iter().map(|item| item.id.as_str()).collect();
    let mut children: HashMap<&str, Vec<&DriveItem>> = HashMap::new();
    let mut shared: Vec<&DriveItem> = Vec::new();
    for item in items {
        match item.parent.as_deref() {
            Some(parent) if parent == root || ids.contains(parent) => {
                children.entry(parent).or_default().push(item);
            }
            // Its parent is not the person's to see: shared with them, or an orphan of their own Drive.
            _ if item.owned_by_me => children.entry(root).or_default().push(item),
            _ => shared.push(item),
        }
    }
    for list in children.values_mut() {
        sort(list);
    }
    sort(&mut shared);

    let mut walk = Walk {
        children: &children,
        out: DriveEntries::default(),
        seen: HashSet::new(),
    };
    if choices.folders.is_empty() {
        walk.out.folders.push(DriveFolder {
            path: Vec::new(),
            id: root.to_owned(),
            parent: None,
            name: String::new(),
        });
        walk.under(root, &[]);
    } else {
        let by_id: HashMap<&str, &DriveItem> =
            items.iter().map(|item| (item.id.as_str(), item)).collect();
        // A chosen folder inside another chosen folder comes with it.
        let mut chosen: Vec<&DriveItem> = items
            .iter()
            .filter(|item| item.mime_type == FOLDER && choices.folders.contains(&item.id))
            .filter(|item| !under_chosen(item, &by_id, &choices.folders))
            .collect();
        sort(&mut chosen);
        for folder in chosen {
            walk.root(folder, &[]);
        }
        // A chosen folder the Drive no longer has (deleted, trashed, unshared) is told, not dropped (AZ-4731).
        for id in &choices.folders {
            let listed = by_id
                .get(id.as_str())
                .is_some_and(|item| item.mime_type == FOLDER);
            if !listed {
                walk.out.entries.push(SourceEntry {
                    path: vec![format!("{MISSING_FOLDER} {id}")],
                    kind: SourceKind::Unreadable {
                        reason: MISSING_REASON.to_owned(),
                    },
                });
            }
        }
    }
    if choices.include_shared && !shared.is_empty() {
        let at = vec![SHARED_FOLDER.to_owned()];
        walk.out.entries.push(SourceEntry {
            path: at.clone(),
            kind: SourceKind::Folder,
        });
        for item in shared {
            walk.root(item, &at);
        }
    }
    walk.out
}

fn under_chosen(item: &DriveItem, by_id: &HashMap<&str, &DriveItem>, chosen: &[String]) -> bool {
    let mut seen = HashSet::new();
    let mut parent = item.parent.as_deref();
    while let Some(id) = parent {
        if !seen.insert(id) {
            return false;
        }
        if chosen.iter().any(|folder| folder == id) {
            return true;
        }
        parent = by_id.get(id).and_then(|above| above.parent.as_deref());
    }
    false
}

fn sort(items: &mut [&DriveItem]) {
    items.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
}

struct Walk<'a> {
    children: &'a HashMap<&'a str, Vec<&'a DriveItem>>,
    out: DriveEntries,
    /// Folders entered, so a parent loop Google should never send cannot loop the walk.
    seen: HashSet<&'a str>,
}

impl<'a> Walk<'a> {
    fn under(&mut self, folder: &'a str, at: &[String]) {
        if !self.seen.insert(folder) {
            return;
        }
        let Some(children) = self.children.get(folder) else {
            return;
        };
        for item in children {
            self.item(item, at);
        }
    }

    /// A chosen folder or a shared item: the top of what the run follows, with no parent in its folder map.
    fn root(&mut self, item: &'a DriveItem, at: &[String]) {
        self.entry(item, at, None);
    }

    fn item(&mut self, item: &'a DriveItem, at: &[String]) {
        self.entry(item, at, item.parent.clone());
    }

    fn entry(&mut self, item: &'a DriveItem, at: &[String], parent: Option<String>) {
        let kind = kind(item);
        let name = match kind {
            Kind::File(Some(export)) => export.file_name(&item.name),
            _ => item.name.clone(),
        };
        let mut path = at.to_vec();
        path.push(name);
        let source = match kind {
            Kind::Folder => SourceKind::Folder,
            Kind::Shortcut => SourceKind::Link,
            Kind::Refused(reason) => SourceKind::Unreadable { reason },
            Kind::File(export) => {
                self.out.files.insert(
                    path.clone(),
                    DriveFile {
                        id: item.id.clone(),
                        export,
                        md5: item.md5.clone(),
                        drive_size: item.size,
                        modified: item.modified,
                        parent: item.parent.clone(),
                        name: item.name.clone(),
                    },
                );
                SourceKind::File {
                    size: item.size.unwrap_or(0),
                    mtime: item.modified,
                }
            }
        };
        let is_folder = source == SourceKind::Folder;
        self.out.entries.push(SourceEntry {
            path: path.clone(),
            kind: source,
        });
        if is_folder {
            self.out.folders.push(DriveFolder {
                path: path.clone(),
                id: item.id.clone(),
                parent,
                name: item.name.clone(),
            });
            self.under(&item.id, &path);
        }
    }
}

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
