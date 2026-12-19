//! The plan of a folder import: IMP-1 to IMP-6 of `_docs/02_task_plans/admin-folder-import/acceptance_criteria.md`.

use contracts::{ImportError, NodeKind, SkipReason, SourceEntry, SourceKind};
use sc_clock::Timestamp;
use sc_names::{name_key, validate_name};
use uuid::Uuid;

use super::{ExistingNode, ExistingTree, Listing, Space, check_target, plan_import};

const GIB: i64 = 1 << 30;
const NOON: i64 = 1_766_145_600_000_000;

fn path(text: &str) -> Vec<String> {
    text.split('/').map(str::to_owned).collect()
}

fn file(at: &str, size: u64, mtime_micros: i64) -> SourceEntry {
    SourceEntry {
        path: path(at),
        kind: SourceKind::File {
            size,
            mtime: Timestamp::from_unix_micros(mtime_micros),
        },
    }
}

fn entry(at: &str, kind: SourceKind) -> SourceEntry {
    SourceEntry {
        path: path(at),
        kind,
    }
}

fn node(kind: NodeKind, size: Option<i64>, mtime_micros: Option<i64>) -> ExistingNode {
    ExistingNode {
        id: Uuid::from_u128(7),
        kind,
        size,
        mtime: mtime_micros.map(Timestamp::from_unix_micros),
        revision: (kind == NodeKind::File).then(|| Uuid::from_u128(8)),
        vault: false,
    }
}

fn listing(children: Vec<(&str, ExistingNode)>) -> Listing {
    children
        .into_iter()
        .map(|(name, node)| (name_key(&validate_name(name).expect("a valid name")), node))
        .collect()
}

fn tree(folders: Vec<(&str, Listing)>) -> ExistingTree {
    let listings = folders
        .into_iter()
        .map(|(at, children)| {
            let key = if at.is_empty() { Vec::new() } else { path(at) };
            (key, children)
        })
        .collect();
    ExistingTree { listings }
}

fn space(free: i64) -> Space {
    Space {
        limit: GIB + free,
        used: GIB,
    }
}

#[test]
fn a_first_run_plans_every_file_and_folder_and_accounts_for_each() {
    // Arrange
    let entries = vec![
        entry("a", SourceKind::Folder),
        file("a/x.txt", 3, NOON),
        entry("b", SourceKind::Folder),
    ];

    // Act
    let plan = plan_import(Vec::new(), &entries, &ExistingTree::default(), space(GIB)).unwrap();

    // Assert
    assert_eq!(plan.folders, vec![path("a"), path("b")]);
    assert_eq!(plan.files.len(), 1);
    assert_eq!(plan.files[0].path, path("a/x.txt"));
    assert_eq!(plan.files[0].existing, None);
    assert_eq!(plan.new_bytes, 3);
    let accounted = plan.files.len() as u64 + plan.already_there + plan.skipped.len() as u64;
    assert_eq!(accounted, 1);
}

#[test]
fn a_rerun_over_an_unchanged_tree_plans_nothing_even_with_sub_second_source_times() {
    // Arrange
    let entries = vec![
        entry("a", SourceKind::Folder),
        file("a/x.txt", 3, NOON + 734_211),
    ];
    let existing = tree(vec![
        ("", listing(vec![("a", node(NodeKind::Folder, None, None))])),
        (
            "a",
            listing(vec![("x.txt", node(NodeKind::File, Some(3), Some(NOON)))]),
        ),
    ]);

    // Act
    let plan = plan_import(Vec::new(), &entries, &existing, space(0)).unwrap();

    // Assert
    assert!(plan.folders.is_empty());
    assert!(plan.files.is_empty());
    assert_eq!(plan.already_there, 1);
    assert_eq!(plan.new_bytes, 0);
}

#[test]
fn a_file_with_another_size_or_time_becomes_a_new_revision_of_the_existing_node() {
    // Arrange
    let entries = vec![
        file("bigger.txt", 5, NOON),
        file("touched.txt", 3, NOON + 60_000_000),
    ];
    let existing = tree(vec![(
        "",
        listing(vec![
            ("bigger.txt", node(NodeKind::File, Some(3), Some(NOON))),
            ("touched.txt", node(NodeKind::File, Some(3), Some(NOON))),
        ]),
    )]);

    // Act
    let plan = plan_import(Vec::new(), &entries, &existing, space(GIB)).unwrap();

    // Assert
    assert_eq!(plan.files.len(), 2);
    for planned in &plan.files {
        let existing = planned.existing.expect("the existing file");
        assert_eq!(existing.node_id, Uuid::from_u128(7));
        assert_eq!(existing.revision_id, Uuid::from_u128(8));
    }
    assert_eq!(plan.new_bytes, 8);
}

#[test]
fn new_bytes_above_the_free_space_refuse_the_run_naming_both() {
    // Arrange
    let entries = vec![file("big.bin", 2_000, NOON)];

    // Act
    let refused = plan_import(Vec::new(), &entries, &ExistingTree::default(), space(1_000));

    // Assert
    match refused {
        Err(ImportError::NoSpace { needed, free }) => {
            assert_eq!(needed, 2_000);
            assert_eq!(free, 1_000);
        }
        other => panic!("expected NoSpace, got {other:?}"),
    }
}

#[test]
fn files_already_there_do_not_count_against_the_free_space() {
    // Arrange
    let entries = vec![file("x.txt", 3, NOON)];
    let existing = tree(vec![(
        "",
        listing(vec![("x.txt", node(NodeKind::File, Some(3), Some(NOON)))]),
    )]);

    // Act
    let plan = plan_import(Vec::new(), &entries, &existing, space(0));

    // Assert
    assert!(plan.is_ok());
}

#[test]
fn each_kind_of_problem_is_skipped_with_its_reason_and_the_rest_is_imported() {
    // Arrange
    let entries = vec![
        entry("l", SourceKind::Link),
        file("bad\u{0}name", 1, NOON),
        entry(
            "u.txt",
            SourceKind::Unreadable {
                reason: "permission denied".to_owned(),
            },
        ),
        file("c", 1, NOON),
        entry("d", SourceKind::Folder),
        file("d/under.txt", 1, NOON),
        file("A.txt", 1, NOON),
        file("a.txt", 1, NOON),
        file("ok.txt", 1, NOON),
    ];
    let existing = tree(vec![(
        "",
        listing(vec![
            ("c", node(NodeKind::Folder, None, None)),
            ("d", node(NodeKind::File, Some(9), Some(NOON))),
        ]),
    )]);

    // Act
    let plan = plan_import(Vec::new(), &entries, &existing, space(GIB)).unwrap();

    // Assert
    let reasons: Vec<_> = plan
        .skipped
        .iter()
        .map(|skip| skip.reason.clone())
        .collect();
    assert_eq!(reasons[0], SkipReason::Link);
    assert!(matches!(reasons[1], SkipReason::RefusedName(_)));
    assert_eq!(
        reasons[2],
        SkipReason::Unreadable("permission denied".to_owned())
    );
    assert_eq!(reasons[3], SkipReason::FolderInTheWay);
    assert_eq!(reasons[4], SkipReason::FileInTheWay);
    assert_eq!(reasons[5], SkipReason::UnderSkippedFolder);
    assert_eq!(reasons[6], SkipReason::SameNameAs("A.txt".to_owned()));
    assert_eq!(reasons.len(), 7);
    let planned: Vec<_> = plan.files.iter().map(|file| file.path.clone()).collect();
    assert_eq!(planned, vec![path("A.txt"), path("ok.txt")]);
}

#[test]
fn a_vault_folder_below_the_target_is_skipped_with_everything_in_it() {
    // Arrange
    let mut vault = node(NodeKind::Folder, None, None);
    vault.vault = true;
    let entries = vec![
        entry("Vault", SourceKind::Folder),
        file("Vault/x.txt", 1, NOON),
    ];
    let existing = tree(vec![("", listing(vec![("Vault", vault)]))]);

    // Act
    let plan = plan_import(Vec::new(), &entries, &existing, space(GIB)).unwrap();

    // Assert
    let reasons: Vec<_> = plan
        .skipped
        .iter()
        .map(|skip| skip.reason.clone())
        .collect();
    assert_eq!(
        reasons,
        vec![SkipReason::InVault, SkipReason::UnderSkippedFolder]
    );
    assert!(plan.files.is_empty());
}

#[test]
fn a_target_in_a_vault_or_on_a_file_is_refused() {
    // Arrange
    let mut vault = node(NodeKind::Folder, None, None);
    vault.vault = true;
    let file_node = node(NodeKind::File, Some(1), Some(NOON));
    let folder = node(NodeKind::Folder, None, None);

    // Act
    let in_vault = check_target("Vault/x", &[vault]);
    let on_file = check_target("notes.txt/x", &[file_node]);
    let fine = check_target("Photos/2024", &[folder]);

    // Assert
    assert!(matches!(in_vault, Err(ImportError::TargetInVault(_))));
    assert!(matches!(on_file, Err(ImportError::TargetNotAFolder(_))));
    assert!(fine.is_ok());
}
