//! AZ-3708 AC-1 (server name rules, IT-02-1) and AC-2 (case-insensitive uniqueness, AC-42), with the feed delta
//! of AC-7: one `seq` per success, none per failure.

use contracts::TreeServiceError;

use crate::tree::mutation_support::Tree;

/// `create_folder_refuses_each_forbidden_name_and_writes_nothing`,
/// `create_folder_stores_each_permitted_name_with_its_exact_spelling`, `a_name_differing_only_in_case_conflicts`
/// and `an_nfd_spelling_conflicts_with_the_nfc_one` on one tree: the four name rules in turn, each with its own
/// before and after counters. G-1 (2026-11-11): an NFC and an NFD spelling are one name, and the first spelling
/// stays stored as sent.
#[tokio::test]
async fn create_folder_applies_the_name_rules_forbidden_permitted_case_and_normalization() {
    // Arrange
    let tree = Tree::new().await;
    let long_refused = "a".repeat(256);
    let refused = [
        "a/b",
        "a\0b",
        ".",
        "..",
        "x\u{7}y",
        "x\u{202E}y",
        long_refused.as_str(),
        "",
    ];
    let long_accepted = "b".repeat(255);
    let accepted = [
        "CON",
        "a:b",
        "..a",
        "trailing.",
        ".hidden",
        "emoji-\u{1F600}",
        long_accepted.as_str(),
        "A.txt",
    ];
    let nfc = "\u{E9}";
    let nfd = "e\u{301}";

    // Act
    let (refused_nodes, refused_seq) = (tree.nodes().await, tree.seq().await);
    let mut refused_outcomes = Vec::new();
    for name in refused {
        refused_outcomes.push(
            tree.service
                .create_folder(tree.account, tree.root, name)
                .await,
        );
    }
    let (refused_nodes_after, refused_seq_after) = (tree.nodes().await, tree.seq().await);

    let accepted_seq = tree.seq().await;
    let mut views = Vec::new();
    for name in accepted {
        views.push(
            tree.service
                .create_folder(tree.account, tree.root, name)
                .await
                .expect("accepted name"),
        );
    }
    let mut stored = Vec::new();
    for view in &views {
        stored.push(
            tree.count(&format!(
                "SELECT count(*) FROM nodes WHERE id = '{}' AND name = '{}' AND parent_id = '{}'",
                view.id,
                view.name.replace('\'', "''"),
                tree.root
            ))
            .await,
        );
    }
    let accepted_seq_after = tree.seq().await;

    tree.service
        .create_folder(tree.account, tree.root, "Docs")
        .await
        .expect("create Docs");
    let (case_nodes, case_seq) = (tree.nodes().await, tree.seq().await);
    let case_outcome = tree
        .service
        .create_folder(tree.account, tree.root, "docs")
        .await;
    let (case_nodes_after, case_seq_after) = (tree.nodes().await, tree.seq().await);

    let first = tree
        .service
        .create_folder(tree.account, tree.root, nfc)
        .await
        .expect("create the NFC spelling");
    let nfd_seq = tree.seq().await;
    let nfd_outcome = tree
        .service
        .create_folder(tree.account, tree.root, nfd)
        .await;
    let nfd_seq_after = tree.seq().await;

    // Assert
    for (name, outcome) in refused.iter().zip(&refused_outcomes) {
        assert!(
            matches!(outcome, Err(TreeServiceError::NameInvalid(reason)) if !reason.is_empty()),
            "forbidden {name:?}: {outcome:?}"
        );
    }
    assert_eq!(
        refused_nodes_after, refused_nodes,
        "forbidden: 0 rows written"
    );
    assert_eq!(refused_seq_after, refused_seq, "forbidden: no seq consumed");
    for ((name, view), count) in accepted.iter().zip(&views).zip(&stored) {
        assert_eq!(*count, 1, "permitted {name:?} stored verbatim");
        assert_eq!(view.name, *name, "permitted {name:?}");
    }
    assert_eq!(
        accepted_seq_after,
        accepted_seq + 8,
        "permitted: one seq per success"
    );
    assert!(
        matches!(case_outcome, Err(TreeServiceError::NameConflict)),
        "case-only difference: {case_outcome:?}"
    );
    assert_eq!(case_nodes_after, case_nodes, "case-only difference: nodes");
    assert_eq!(case_seq_after, case_seq, "case-only difference: seq");
    assert!(
        matches!(nfd_outcome, Err(TreeServiceError::NameConflict)),
        "NFD against NFC: {nfd_outcome:?}"
    );
    assert_eq!(first.name, nfc, "NFD against NFC: the first spelling stays");
    assert_eq!(nfd_seq_after, nfd_seq, "NFD against NFC: seq");
    tree.finish().await;
}
