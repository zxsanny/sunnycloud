//! A change list as the steps of a sync (AZ-4724 AC-1): new, changed, moved into and out of the chosen folders,
//! deleted (kept here); folders moved, renamed and new; what sync leaves to a new run.

use std::collections::{HashMap, HashSet};

use contracts::{NodeKind, SourceEntry};
use sc_clock::Timestamp;
use sc_names::{name_key, validate_name};
use uuid::Uuid;

use super::super::changes::DriveChange;
use super::super::listing::{DriveEntries, DriveFolder, DriveItem, Export};
use super::super::plan::Copied;
use super::{DrivePlace, MapFolder, Move, SyncPlan, folder_map, sync_steps};
use crate::import::plan::{ExistingNode, ExistingTree, Listing};

const NOON: i64 = 1_766_145_600_000_000;
const ROOT: &str = "root";
const PHOTOS: &str = "photos";
const TRIPS: &str = "trips";
const ELSEWHERE: &str = "elsewhere";

fn node(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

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

fn file(id: &str, name: &str, parent: &str) -> DriveChange {
    DriveChange::Now(item(id, name, "image/jpeg", Some(parent)))
}

fn folder(id: &str, name: &str, parent: &str) -> DriveChange {
    DriveChange::Now(item(
        id,
        name,
        "application/vnd.google-apps.folder",
        Some(parent),
    ))
}

fn mapped(node: Option<Uuid>, parent: Option<&str>, name: &str) -> MapFolder {
    MapFolder {
        node,
        parent: parent.map(str::to_owned),
        name: name.to_owned(),
    }
}

/// The whole Drive at the target: its root, "Photos" in it and "Trips" in Photos; `elsewhere` is a Drive folder the
/// run does not hold.
fn whole_drive() -> HashMap<String, MapFolder> {
    HashMap::from([
        (ROOT.to_owned(), mapped(Some(node(1)), None, "")),
        (
            PHOTOS.to_owned(),
            mapped(Some(node(2)), Some(ROOT), "Photos"),
        ),
        (
            TRIPS.to_owned(),
            mapped(Some(node(3)), Some(PHOTOS), "Trips"),
        ),
    ])
}

fn copied(id: &str, node_id: Uuid, parent: &str, name: &str) -> (String, Copied) {
    let copy = Copied {
        node_id,
        md5: Some(format!("md5-{id}")),
        modified: Timestamp::from_unix_micros(NOON),
        drive_size: Some(10),
        drive_parent: Some(parent.to_owned()),
        drive_name: Some(name.to_owned()),
    };
    (id.to_owned(), copy)
}

fn names(path: &[String]) -> Vec<&str> {
    path.iter().map(String::as_str).collect()
}

#[test]
fn a_new_file_inside_is_copied_into_its_folder() {
    // Arrange
    let changes = [file("f", "beach.jpg", TRIPS)];

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &HashMap::new());

    // Assert
    assert_eq!(plan.copies.len(), 1);
    let copy = &plan.copies[0];
    assert_eq!(
        (copy.folder.as_str(), copy.name.as_str()),
        (TRIPS, "beach.jpg")
    );
    assert_eq!(names(&copy.path), ["Photos", "Trips", "beach.jpg"]);
    assert_eq!(copy.file.parent.as_deref(), Some(TRIPS));
    assert!(plan.moves.is_empty() && !plan.replan);
}

#[test]
fn a_changed_file_is_copied_again_and_an_unchanged_one_is_not() {
    // Arrange
    let mut changed = item("f", "a.jpg", "image/jpeg", Some(PHOTOS));
    changed.md5 = Some("new".to_owned());
    let changes = [DriveChange::Now(changed), file("g", "b.jpg", PHOTOS)];
    let copies = HashMap::from([
        copied("f", node(10), PHOTOS, "a.jpg"),
        copied("g", node(11), PHOTOS, "b.jpg"),
    ]);

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &copies);

    // Assert
    assert_eq!(plan.copies.len(), 1);
    assert_eq!(plan.copies[0].file.id, "f");
    assert!(plan.moves.is_empty());
}

#[test]
fn a_google_doc_is_copied_by_its_time_and_size_under_its_export_name() {
    // Arrange
    let mut doc = item(
        "d",
        "Notes",
        "application/vnd.google-apps.document",
        Some(PHOTOS),
    );
    doc.md5 = None;
    doc.modified = Timestamp::from_unix_micros(NOON + 1);
    let copies = HashMap::from([copied("d", node(10), PHOTOS, "Notes")]);

    // Act
    let plan = sync_steps(&[DriveChange::Now(doc)], &whole_drive(), &copies);

    // Assert
    assert_eq!(plan.copies.len(), 1);
    assert_eq!(plan.copies[0].name, "Notes.docx");
    assert_eq!(plan.copies[0].file.export, Some(Export::Docx));
}

#[test]
fn a_copied_file_moved_or_renamed_inside_is_moved_here_without_a_new_copy() {
    // Arrange
    let changes = [file("f", "sunset.jpg", TRIPS)];
    let copies = HashMap::from([copied("f", node(10), PHOTOS, "a.jpg")]);

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &copies);

    // Assert
    assert_eq!(
        plan.moves,
        [Move {
            node: node(10),
            to: Some(TRIPS.to_owned()),
            name: "sunset.jpg".to_owned(),
        }]
    );
    assert_eq!(
        plan.file_places,
        [DrivePlace {
            id: "f".to_owned(),
            parent: Some(TRIPS.to_owned()),
            name: "sunset.jpg".to_owned(),
        }]
    );
    assert!(plan.copies.is_empty());
}

#[test]
fn a_file_moved_into_the_chosen_folders_is_copied() {
    // Arrange: never copied, it was outside before.
    let changes = [file("f", "a.jpg", PHOTOS)];

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &HashMap::new());

    // Assert
    assert_eq!(plan.copies.len(), 1);
}

#[test]
fn a_file_moved_out_of_the_chosen_folders_stays_here() {
    // Arrange
    let mut map = whole_drive();
    map.remove(ROOT);
    map.insert(PHOTOS.to_owned(), mapped(Some(node(2)), None, "Photos"));
    let changes = [file("f", "a.jpg", ELSEWHERE)];
    let copies = HashMap::from([copied("f", node(10), PHOTOS, "a.jpg")]);

    // Act
    let plan = sync_steps(&changes, &map, &copies);

    // Assert
    assert_eq!(plan, SyncPlan::default());
}

#[test]
fn a_deleted_or_trashed_file_stays_here() {
    // Arrange
    let changes = [DriveChange::Gone("f".to_owned())];
    let copies = HashMap::from([copied("f", node(10), PHOTOS, "a.jpg")]);

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &copies);

    // Assert
    assert_eq!(plan, SyncPlan::default());
}

#[test]
fn the_last_change_of_a_file_counts() {
    // Arrange: added, then trashed in the same list.
    let changes = [
        file("f", "a.jpg", PHOTOS),
        DriveChange::Gone("f".to_owned()),
    ];

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &HashMap::new());

    // Assert
    assert!(plan.copies.is_empty());
}

#[test]
fn a_folder_moved_inside_is_moved_and_one_moved_out_stays_with_its_files_no_longer_followed() {
    // Arrange: Trips moves out of the Drive's folders the run holds; a file in it changes.
    let mut map = whole_drive();
    map.remove(ROOT);
    map.insert(PHOTOS.to_owned(), mapped(Some(node(2)), None, "Photos"));
    let changes = [
        folder(TRIPS, "Trips", ELSEWHERE),
        file("f", "new.jpg", TRIPS),
    ];

    // Act
    let plan = sync_steps(&changes, &map, &HashMap::new());

    // Assert
    assert!(plan.moves.is_empty());
    assert!(plan.copies.is_empty());
    assert_eq!(
        plan.folder_places,
        [DrivePlace {
            id: TRIPS.to_owned(),
            parent: Some(ELSEWHERE.to_owned()),
            name: "Trips".to_owned(),
        }]
    );

    // Arrange: Trips moves to the Drive's root and is renamed.
    let changes = [folder(TRIPS, "Travel", ROOT)];

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &HashMap::new());

    // Assert
    assert_eq!(
        plan.moves,
        [Move {
            node: node(3),
            to: Some(ROOT.to_owned()),
            name: "Travel".to_owned(),
        }]
    );
}

#[test]
fn a_chosen_folder_is_renamed_in_place_and_the_drives_root_never() {
    // Arrange
    let mut map = HashMap::from([(PHOTOS.to_owned(), mapped(Some(node(2)), None, "Photos"))]);
    let changes = [folder(PHOTOS, "Pictures", ELSEWHERE)];

    // Act
    let plan = sync_steps(&changes, &map, &HashMap::new());

    // Assert
    assert_eq!(
        plan.moves,
        [Move {
            node: node(2),
            to: None,
            name: "Pictures".to_owned(),
        }]
    );

    // Arrange
    map = whole_drive();
    let changes = [DriveChange::Now(item(
        ROOT,
        "My Drive",
        "application/vnd.google-apps.folder",
        None,
    ))];

    // Act
    let plan = sync_steps(&changes, &map, &HashMap::new());

    // Assert
    assert_eq!(plan, SyncPlan::default());
}

#[test]
fn a_new_folder_inside_is_created_and_the_run_planned_again() {
    // Arrange: a new folder with a new folder in it, and a file moved into it.
    let changes = [
        folder("sub", "Sub", "new"),
        folder("new", "New", PHOTOS),
        file("f", "a.jpg", "sub"),
        file("g", "b.jpg", "sub"),
    ];
    let copies = HashMap::from([copied("f", node(10), PHOTOS, "a.jpg")]);

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &copies);

    // Assert
    assert!(plan.replan);
    let created: Vec<&str> = plan
        .new_folders
        .iter()
        .map(|folder| folder.id.as_str())
        .collect();
    assert_eq!(created, ["new", "sub"]);
    assert_eq!(
        plan.moves,
        [Move {
            node: node(10),
            to: Some("sub".to_owned()),
            name: "a.jpg".to_owned(),
        }]
    );
    assert!(plan.copies.is_empty(), "the new plan copies them");
}

#[test]
fn a_folder_the_plan_skipped_is_not_new_and_its_files_are_not_followed() {
    // Arrange
    let mut map = whole_drive();
    map.insert("vault".to_owned(), mapped(None, Some(PHOTOS), "Vault"));
    let changes = [
        folder("vault", "Vault", PHOTOS),
        file("f", "a.jpg", "vault"),
    ];

    // Act
    let plan = sync_steps(&changes, &map, &HashMap::new());

    // Assert
    assert_eq!(plan, SyncPlan::default());
}

#[test]
fn shortcuts_forms_and_files_outside_are_left_to_a_new_run() {
    // Arrange
    let changes = [
        DriveChange::Now(item(
            "s",
            "link",
            "application/vnd.google-apps.shortcut",
            Some(PHOTOS),
        )),
        DriveChange::Now(item(
            "q",
            "Quiz",
            "application/vnd.google-apps.form",
            Some(PHOTOS),
        )),
        DriveChange::Now(item("x", "shared.jpg", "image/jpeg", None)),
        file("y", "far.jpg", ELSEWHERE),
    ];

    // Act
    let plan = sync_steps(&changes, &whole_drive(), &HashMap::new());

    // Assert
    assert_eq!(plan, SyncPlan::default());
}

#[test]
fn the_folder_map_keeps_the_plans_folders_and_the_skipped_ones_without_a_folder_here() {
    // Arrange: "Photos" exists in the target; "Trips" was created by the plan; "Vault" is a vault here.
    let place = |path: &[&str], id: &str, parent: Option<&str>, name: &str| DriveFolder {
        path: path.iter().map(|part| (*part).to_owned()).collect(),
        id: id.to_owned(),
        parent: parent.map(str::to_owned),
        name: name.to_owned(),
    };
    let listing = DriveEntries {
        entries: Vec::<SourceEntry>::new(),
        files: HashMap::new(),
        folders: vec![
            place(&[], ROOT, None, ""),
            place(&["Photos"], PHOTOS, Some(ROOT), "Photos"),
            place(&["Photos", "Trips"], TRIPS, Some(PHOTOS), "Trips"),
            place(&["Vault"], "vault", Some(ROOT), "Vault"),
        ],
    };
    let existing_node = |id: Uuid, vault: bool| ExistingNode {
        id,
        kind: NodeKind::Folder,
        size: None,
        mtime: None,
        revision: None,
        vault,
    };
    let mut target = Listing::new();
    for (name, id, vault) in [("Photos", node(2), false), ("Vault", node(4), true)] {
        let key = name_key(&validate_name(name).expect("a valid name"));
        target.insert(key, existing_node(id, vault));
    }
    let existing = ExistingTree {
        listings: HashMap::from([(Vec::new(), target)]),
    };
    let ids = HashMap::from([
        (Vec::new(), node(1)),
        (vec!["Photos".to_owned(), "Trips".to_owned()], node(3)),
    ]);
    let vault_path = vec!["Vault".to_owned()];
    let skipped = HashSet::from([&vault_path]);

    // Act
    let map: HashMap<String, MapFolder> = folder_map(&listing, &existing, &ids, &skipped)
        .into_iter()
        .collect();

    // Assert
    assert_eq!(map[ROOT], mapped(Some(node(1)), None, ""));
    assert_eq!(map[PHOTOS], mapped(Some(node(2)), Some(ROOT), "Photos"));
    assert_eq!(map[TRIPS], mapped(Some(node(3)), Some(PHOTOS), "Trips"));
    assert_eq!(map["vault"], mapped(None, Some(ROOT), "Vault"));
}
