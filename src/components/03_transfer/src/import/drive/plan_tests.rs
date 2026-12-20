//! The plan of a Drive run and the moves of a run: AZ-4723 AC-1 (new, changed, already there), AC-2 (the space
//! check) and AC-3 (pause, resume, cancel; a landed commit is not copied again); AZ-4724's sync switches.

use std::collections::HashMap;

use contracts::{
    DriveImportChoices, DriveRunAction, DriveRunState, ExistingFile, ImportError, NodeKind,
};
use sc_clock::Timestamp;
use sc_names::{name_key, validate_name};
use uuid::Uuid;

use super::super::listing::{DriveItem, drive_entries};
use super::{Acted, Copied, NotNow, after_action, landed, plan_drive};
use crate::import::plan::{ExistingNode, ExistingTree, Listing, Space};

const ROOT: &str = "root-id";
const NOON: i64 = 1_766_145_600_000_000;
const HOUR: i64 = 3_600_000_000;
const GIB: i64 = 1 << 30;

fn binary(id: &str, name: &str, size: u64, md5: &str) -> DriveItem {
    DriveItem {
        id: id.to_owned(),
        name: name.to_owned(),
        mime_type: "application/pdf".to_owned(),
        parent: Some(ROOT.to_owned()),
        size: Some(size),
        md5: Some(md5.to_owned()),
        modified: Timestamp::from_unix_micros(NOON),
        owned_by_me: true,
        can_download: true,
    }
}

fn sheet(id: &str, name: &str, size: u64, modified: i64) -> DriveItem {
    DriveItem {
        mime_type: "application/vnd.google-apps.spreadsheet".to_owned(),
        md5: None,
        modified: Timestamp::from_unix_micros(modified),
        ..binary(id, name, size, "")
    }
}

fn whole_drive() -> DriveImportChoices {
    DriveImportChoices {
        folders: Vec::new(),
        include_shared: false,
        target: "Google Drive".to_owned(),
        keep_in_sync: true,
    }
}

fn file_node(id: u128, size: i64, mtime: i64) -> ExistingNode {
    ExistingNode {
        id: Uuid::from_u128(id),
        kind: NodeKind::File,
        size: Some(size),
        mtime: Some(Timestamp::from_unix_micros(mtime)),
        revision: Some(Uuid::from_u128(id + 1000)),
        vault: false,
    }
}

/// The target holding `nodes` by name.
fn target_with(nodes: &[(&str, ExistingNode)]) -> ExistingTree {
    let listing: Listing = nodes
        .iter()
        .map(|(name, node)| {
            let valid = validate_name(name).expect("a valid name");
            (name_key(&valid), node.clone())
        })
        .collect();
    let mut tree = ExistingTree::default();
    tree.listings.insert(Vec::new(), listing);
    tree
}

fn space(free: i64) -> Space {
    Space {
        limit: free,
        used: 0,
    }
}

fn copied(node: u128, md5: Option<&str>, modified: i64, size: u64) -> Copied {
    Copied {
        drive_parent: None,
        drive_name: None,
        node_id: Uuid::from_u128(node),
        md5: md5.map(str::to_owned),
        modified: Timestamp::from_unix_micros(modified),
        drive_size: Some(size),
    }
}

fn planned_names(plan: &contracts::ImportPlan) -> Vec<String> {
    plan.files.iter().map(|file| file.path.join("/")).collect()
}

#[test]
fn a_file_never_copied_and_absent_from_the_target_is_new() {
    // Arrange
    let listing = drive_entries(&[binary("a", "a.pdf", 10, "m1")], ROOT, &whole_drive());

    // Act
    let plan = plan_drive(
        Vec::new(),
        &listing,
        &HashMap::new(),
        &ExistingTree::default(),
        space(GIB),
    )
    .expect("a plan");

    // Assert
    assert_eq!(planned_names(&plan), ["a.pdf"]);
    assert_eq!(plan.files[0].existing, None);
    assert_eq!(plan.new_bytes, 10);
}

#[test]
fn a_binary_file_with_the_checksum_of_its_copy_is_already_there_and_a_new_checksum_is_a_change() {
    // Arrange: both copied to their nodes by an earlier run; "b.pdf" changed in Drive since.
    let items = [
        binary("a", "a.pdf", 10, "m1"),
        binary("b", "b.pdf", 10, "m2"),
    ];
    let listing = drive_entries(&items, ROOT, &whole_drive());
    let copies = HashMap::from([
        ("a".to_owned(), copied(1, Some("m1"), NOON, 10)),
        ("b".to_owned(), copied(2, Some("old"), NOON, 10)),
    ]);
    let existing = target_with(&[
        ("a.pdf", file_node(1, 10, NOON)),
        ("b.pdf", file_node(2, 10, NOON)),
    ]);

    // Act
    let plan = plan_drive(Vec::new(), &listing, &copies, &existing, space(GIB)).expect("a plan");

    // Assert
    assert_eq!(plan.already_there, 1);
    assert_eq!(planned_names(&plan), ["b.pdf"]);
    assert_eq!(
        plan.files[0].existing,
        Some(ExistingFile {
            node_id: Uuid::from_u128(2),
            revision_id: Uuid::from_u128(1002),
        })
    );
}

#[test]
fn a_google_type_is_compared_by_its_modification_time_and_size() {
    // Arrange: the copy of "Same" has Google's time and size; "Edited" was edited, "Grown" grew.
    let items = [
        sheet("s", "Same", 50, NOON),
        sheet("e", "Edited", 50, NOON + HOUR),
        sheet("g", "Grown", 60, NOON),
    ];
    let listing = drive_entries(&items, ROOT, &whole_drive());
    let copies = HashMap::from([
        ("s".to_owned(), copied(1, None, NOON, 50)),
        ("e".to_owned(), copied(2, None, NOON, 50)),
        ("g".to_owned(), copied(3, None, NOON, 50)),
    ]);
    // The exported files are larger than Google's count: their size is never compared.
    let existing = target_with(&[
        ("Same.xlsx", file_node(1, 7_000, NOON)),
        ("Edited.xlsx", file_node(2, 7_000, NOON)),
        ("Grown.xlsx", file_node(3, 7_000, NOON)),
    ]);

    // Act
    let plan = plan_drive(Vec::new(), &listing, &copies, &existing, space(GIB)).expect("a plan");

    // Assert
    assert_eq!(plan.already_there, 1);
    assert_eq!(planned_names(&plan), ["Edited.xlsx", "Grown.xlsx"]);
}

#[test]
fn without_a_copy_a_binary_file_is_compared_by_size_and_time_and_an_export_by_time() {
    // Arrange: no earlier run; the target already holds files of these names.
    let items = [
        binary("a", "a.pdf", 10, "m1"),
        binary("b", "b.pdf", 10, "m2"),
        sheet("s", "Sheet", 50, NOON),
    ];
    let listing = drive_entries(&items, ROOT, &whole_drive());
    let existing = target_with(&[
        ("a.pdf", file_node(1, 10, NOON)),
        ("b.pdf", file_node(2, 11, NOON)),
        ("Sheet.xlsx", file_node(3, 7_000, NOON)),
    ]);

    // Act
    let plan =
        plan_drive(Vec::new(), &listing, &HashMap::new(), &existing, space(GIB)).expect("a plan");

    // Assert
    assert_eq!(plan.already_there, 2);
    assert_eq!(planned_names(&plan), ["b.pdf"]);
}

#[test]
fn a_copy_to_another_node_than_the_one_at_its_place_does_not_count() {
    // Arrange: the person replaced the copied file with another one of the same name and size.
    let listing = drive_entries(&[binary("a", "a.pdf", 10, "m1")], ROOT, &whole_drive());
    let copies = HashMap::from([("a".to_owned(), copied(1, Some("m1"), NOON, 10))]);
    let existing = target_with(&[("a.pdf", file_node(9, 10, NOON - HOUR))]);

    // Act
    let plan = plan_drive(Vec::new(), &listing, &copies, &existing, space(GIB)).expect("a plan");

    // Assert
    assert_eq!(planned_names(&plan), ["a.pdf"]);
}

#[test]
fn skipped_drive_entries_carry_their_reason_into_the_plan() {
    // Arrange
    let mut form = binary("f", "Survey", 0, "");
    form.mime_type = "application/vnd.google-apps.form".to_owned();
    let listing = drive_entries(&[form], ROOT, &whole_drive());

    // Act
    let plan = plan_drive(
        Vec::new(),
        &listing,
        &HashMap::new(),
        &ExistingTree::default(),
        space(GIB),
    )
    .expect("a plan");

    // Assert
    assert_eq!(plan.skipped.len(), 1);
    assert_eq!(
        plan.skipped[0].reason,
        contracts::SkipReason::Unreadable("a Google Form cannot be exported".to_owned())
    );
}

#[test]
fn a_missing_chosen_folder_is_skipped_and_the_others_are_planned() {
    // Arrange
    let mut work = binary("w", "Work", 0, "");
    work.mime_type = "application/vnd.google-apps.folder".to_owned();
    let mut file = binary("f", "a.pdf", 10, "m1");
    file.parent = Some("w".to_owned());
    let choices = contracts::DriveImportChoices {
        folders: vec!["w".to_owned(), "gone".to_owned()],
        ..whole_drive()
    };
    let listing = drive_entries(&[work, file], ROOT, &choices);

    // Act
    let plan = plan_drive(
        Vec::new(),
        &listing,
        &HashMap::new(),
        &ExistingTree::default(),
        space(GIB),
    )
    .expect("a plan");

    // Assert
    assert_eq!(plan.files.len(), 1);
    assert_eq!(plan.skipped.len(), 1);
    assert_eq!(
        plan.skipped[0].reason,
        contracts::SkipReason::Unreadable(
            "the folder is no longer in your Google Drive".to_owned()
        )
    );
}

#[test]
fn the_space_check_refuses_a_plan_larger_than_the_free_space() {
    // Arrange
    let items = [
        binary("a", "a.pdf", 600, "m1"),
        binary("b", "b.pdf", 500, "m2"),
    ];
    let listing = drive_entries(&items, ROOT, &whole_drive());

    // Act
    let refused = plan_drive(
        Vec::new(),
        &listing,
        &HashMap::new(),
        &ExistingTree::default(),
        space(1_000),
    );

    // Assert
    assert!(matches!(
        refused,
        Err(ImportError::NoSpace {
            needed: 1_100,
            free: 1_000
        })
    ));
}

#[test]
fn the_space_check_accepts_a_plan_that_fits_and_counts_only_new_bytes() {
    // Arrange: "a.pdf" is already there, so only "b.pdf" needs space.
    let items = [
        binary("a", "a.pdf", 600, "m1"),
        binary("b", "b.pdf", 500, "m2"),
    ];
    let listing = drive_entries(&items, ROOT, &whole_drive());
    let copies = HashMap::from([("a".to_owned(), copied(1, Some("m1"), NOON, 600))]);
    let existing = target_with(&[("a.pdf", file_node(1, 600, NOON))]);

    // Act
    let plan = plan_drive(Vec::new(), &listing, &copies, &existing, space(500)).expect("a plan");

    // Assert
    assert_eq!(plan.new_bytes, 500);
}

#[test]
fn pause_resume_and_cancel_move_the_run_between_its_states() {
    // Arrange
    use DriveRunAction::{Cancel, Pause, Resume};
    use DriveRunState::{Cancelled, Done, Failed, Paused, Planning, Running, Syncing};
    let state = |acted: Result<Acted, NotNow>| acted.map(|acted| acted.state);

    // Act + Assert
    assert_eq!(state(after_action(Running, true, true, Pause)), Ok(Paused));
    assert_eq!(
        state(after_action(Planning, false, false, Pause)),
        Ok(Paused)
    );
    assert_eq!(state(after_action(Paused, true, true, Resume)), Ok(Running));
    assert_eq!(
        state(after_action(Paused, false, false, Resume)),
        Ok(Planning)
    );
    for from in [Planning, Running, Paused, Syncing] {
        assert_eq!(state(after_action(from, true, true, Cancel)), Ok(Cancelled));
    }
    assert_eq!(after_action(Running, true, true, Resume), Err(NotNow));
    assert_eq!(after_action(Paused, true, true, Pause), Err(NotNow));
    assert_eq!(after_action(Syncing, true, true, Pause), Err(NotNow));
    for from in [Done, Cancelled, Failed] {
        for action in [Pause, Resume, Cancel] {
            assert_eq!(after_action(from, true, true, action), Err(NotNow));
        }
    }
}

#[test]
fn keep_in_sync_off_ends_a_syncing_run_and_on_brings_a_done_one_back() {
    // Arrange
    use DriveRunAction::{SyncOff, SyncOn};
    use DriveRunState::{Cancelled, Done, Failed, Paused, Planning, Running, Syncing};
    let acted = |state, keep| {
        Ok(Acted {
            state,
            keep_in_sync: Some(keep),
        })
    };

    // Act + Assert
    assert_eq!(
        after_action(Syncing, true, true, SyncOff),
        acted(Done, false)
    );
    for from in [Planning, Running, Paused] {
        assert_eq!(after_action(from, true, true, SyncOff), acted(from, false));
        assert_eq!(after_action(from, true, true, SyncOn), acted(from, true));
    }
    assert_eq!(
        after_action(Syncing, true, true, SyncOn),
        acted(Syncing, true)
    );
    assert_eq!(after_action(Done, true, true, SyncOn), acted(Syncing, true));
    assert_eq!(after_action(Done, true, false, SyncOn), Err(NotNow));
    for from in [Done, Cancelled, Failed] {
        assert_eq!(after_action(from, true, true, SyncOff), Err(NotNow));
    }
    for from in [Cancelled, Failed] {
        assert_eq!(after_action(from, true, true, SyncOn), Err(NotNow));
    }
}

#[test]
fn a_commit_that_landed_before_a_restart_is_recognised_and_one_that_did_not_is_not() {
    // Arrange
    let mtime = Timestamp::from_unix_micros(NOON);
    let replaced = Some(Uuid::from_u128(1001));
    let new_copy = file_node(1, 10, NOON);
    let old_revision = file_node(1, 10, NOON - HOUR);

    // Act + Assert: a new file is there with Google's time; a changed one has a newer revision.
    assert!(landed(mtime, None, Some(&new_copy)));
    let mut changed = new_copy.clone();
    changed.revision = Some(Uuid::from_u128(5));
    assert!(landed(mtime, replaced, Some(&changed)));
    // Nothing there yet, the old revision still current, or another file's time: copy it.
    assert!(!landed(mtime, None, None));
    assert!(!landed(mtime, replaced, Some(&new_copy)));
    assert!(!landed(mtime, None, Some(&old_revision)));
}
