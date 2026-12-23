//! A Drive listing as plan entries (AZ-4723 AC-1): the export format of each Google type, the skip reasons, the
//! roots and the folder order.

use contracts::{DriveImportChoices, SourceKind};
use sc_clock::Timestamp;

use super::{DriveItem, Export, SHARED_FOLDER, drive_entries};

const ROOT: &str = "root-id";
const NOON: i64 = 1_766_145_600_000_000;

fn item(id: &str, name: &str, mime_type: &str, parent: Option<&str>) -> DriveItem {
    DriveItem {
        id: id.to_owned(),
        name: name.to_owned(),
        mime_type: mime_type.to_owned(),
        parent: parent.map(str::to_owned),
        size: Some(10),
        md5: Some(format!("md5-{id}")),
        modified: Timestamp::from_unix_micros(NOON),
        owned_by_me: true,
        can_download: true,
    }
}

fn folder(id: &str, name: &str, parent: Option<&str>) -> DriveItem {
    item(id, name, "application/vnd.google-apps.folder", parent)
}

fn whole_drive() -> DriveImportChoices {
    DriveImportChoices {
        folders: Vec::new(),
        include_shared: false,
        target: "Google Drive".to_owned(),
        keep_in_sync: true,
    }
}

fn paths(entries: &super::DriveEntries) -> Vec<String> {
    entries
        .entries
        .iter()
        .map(|entry| entry.path.join("/"))
        .collect()
}

#[test]
fn google_types_become_office_files_and_png_with_their_export_format() {
    // Arrange
    let items = vec![
        item(
            "d",
            "Notes",
            "application/vnd.google-apps.document",
            Some(ROOT),
        ),
        item(
            "s",
            "Budget",
            "application/vnd.google-apps.spreadsheet",
            Some(ROOT),
        ),
        item(
            "p",
            "Talk",
            "application/vnd.google-apps.presentation",
            Some(ROOT),
        ),
        item(
            "g",
            "Plan",
            "application/vnd.google-apps.drawing",
            Some(ROOT),
        ),
        item("b", "photo.jpg", "image/jpeg", Some(ROOT)),
    ];

    // Act
    let listing = drive_entries(&items, ROOT, &whole_drive());

    // Assert
    let export = |path: &str| listing.files[&vec![path.to_owned()]].export;
    assert_eq!(export("Notes.docx"), Some(Export::Docx));
    assert_eq!(export("Budget.xlsx"), Some(Export::Xlsx));
    assert_eq!(export("Talk.pptx"), Some(Export::Pptx));
    assert_eq!(export("Plan.png"), Some(Export::Png));
    assert_eq!(export("photo.jpg"), None);
    assert_eq!(
        Export::Docx.mime_type(),
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    );
    assert_eq!(
        Export::Xlsx.mime_type(),
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    );
    assert_eq!(
        Export::Pptx.mime_type(),
        "application/vnd.openxmlformats-officedocument.presentationml.presentation"
    );
    assert_eq!(Export::Png.mime_type(), "image/png");
}

#[test]
fn an_export_name_that_ends_with_its_extension_keeps_it() {
    // Arrange
    let items = vec![item(
        "d",
        "Report.DOCX",
        "application/vnd.google-apps.document",
        Some(ROOT),
    )];

    // Act
    let listing = drive_entries(&items, ROOT, &whole_drive());

    // Assert
    assert_eq!(paths(&listing), ["Report.DOCX"]);
}

#[test]
fn forms_sites_shortcuts_and_blocked_downloads_are_skipped_with_their_reason() {
    // Arrange
    let mut blocked = item("x", "secret.pdf", "application/pdf", Some(ROOT));
    blocked.can_download = false;
    let items = vec![
        item(
            "f",
            "Survey",
            "application/vnd.google-apps.form",
            Some(ROOT),
        ),
        item(
            "w",
            "Team site",
            "application/vnd.google-apps.site",
            Some(ROOT),
        ),
        item(
            "k",
            "Link",
            "application/vnd.google-apps.shortcut",
            Some(ROOT),
        ),
        blocked,
    ];

    // Act
    let listing = drive_entries(&items, ROOT, &whole_drive());

    // Assert
    let kinds: Vec<(String, SourceKind)> = listing
        .entries
        .iter()
        .map(|entry| (entry.path.join("/"), entry.kind.clone()))
        .collect();
    let unreadable = |reason: &str| SourceKind::Unreadable {
        reason: reason.to_owned(),
    };
    assert_eq!(
        kinds,
        [
            ("Link".to_owned(), SourceKind::Link),
            (
                "Survey".to_owned(),
                unreadable("a Google Form cannot be exported")
            ),
            (
                "Team site".to_owned(),
                unreadable("a Google Site cannot be exported")
            ),
            (
                "secret.pdf".to_owned(),
                unreadable("the owner does not allow downloads")
            ),
        ]
    );
    assert!(listing.files.is_empty());
}

#[test]
fn the_whole_drive_lists_a_folder_before_its_content_and_leaves_shared_files_out() {
    // Arrange
    let mut shared = item("o", "from-a-friend.pdf", "application/pdf", None);
    shared.owned_by_me = false;
    let items = vec![
        item("2", "b.txt", "text/plain", Some("1")),
        folder("1", "Photos", Some(ROOT)),
        item("3", "a.txt", "text/plain", Some(ROOT)),
        shared,
    ];

    // Act
    let listing = drive_entries(&items, ROOT, &whole_drive());

    // Assert
    assert_eq!(paths(&listing), ["Photos", "Photos/b.txt", "a.txt"]);
}

#[test]
fn shared_files_go_under_their_own_folder_when_asked_for() {
    // Arrange
    let mut shared = item("o", "from-a-friend.pdf", "application/pdf", None);
    shared.owned_by_me = false;
    let choices = DriveImportChoices {
        include_shared: true,
        ..whole_drive()
    };

    // Act
    let listing = drive_entries(&[shared], ROOT, &choices);

    // Assert
    assert_eq!(
        paths(&listing),
        [
            SHARED_FOLDER.to_owned(),
            format!("{SHARED_FOLDER}/from-a-friend.pdf")
        ]
    );
}

#[test]
fn chosen_folders_become_folders_of_the_target_and_a_nested_choice_comes_with_its_parent() {
    // Arrange
    let items = vec![
        folder("1", "Work", Some(ROOT)),
        folder("2", "2024", Some("1")),
        item("3", "q1.pdf", "application/pdf", Some("2")),
        folder("4", "Music", Some(ROOT)),
        item("5", "left-out.txt", "text/plain", Some(ROOT)),
    ];
    let choices = DriveImportChoices {
        folders: vec!["2".to_owned(), "1".to_owned()],
        ..whole_drive()
    };

    // Act
    let listing = drive_entries(&items, ROOT, &choices);

    // Assert
    assert_eq!(paths(&listing), ["Work", "Work/2024", "Work/2024/q1.pdf"]);
}

#[test]
fn a_chosen_folder_the_drive_no_longer_has_is_a_skipped_entry_with_its_reason() {
    // Arrange
    let items = vec![
        folder("1", "Work", Some(ROOT)),
        item("3", "q1.pdf", "application/pdf", Some("1")),
        item("gone", "a file, not a folder", "text/plain", Some(ROOT)),
    ];
    let choices = DriveImportChoices {
        folders: vec!["1".to_owned(), "deleted-9".to_owned(), "gone".to_owned()],
        ..whole_drive()
    };

    // Act
    let listing = drive_entries(&items, ROOT, &choices);

    // Assert
    assert_eq!(
        paths(&listing),
        [
            "Work",
            "Work/q1.pdf",
            "Google Drive folder deleted-9",
            "Google Drive folder gone"
        ]
    );
    let missing = &listing.entries[2].kind;
    assert_eq!(
        *missing,
        SourceKind::Unreadable {
            reason: "the folder is no longer in your Google Drive".to_owned()
        }
    );
    assert!(listing.files.keys().all(|path| path[0] == "Work"));
}
