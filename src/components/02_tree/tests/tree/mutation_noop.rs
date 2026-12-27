//! AZ-3708 review decision (owner): an `update_node` with no move and no new spelling returns the node as it is,
//! with no write, no stamp and no notify; the guard still runs first, and `NotFound`/`IsRoot` are unchanged.

use contracts::{NodeView, TreeServiceError};
use uuid::Uuid;

use crate::tree::mutation_support::Tree;

/// A folder created through the service, so its `seq` and `updated_at` are the service's own.
async fn created(tree: &Tree, name: &str) -> NodeView {
    tree.service
        .create_folder(tree.account, tree.root, name)
        .await
        .expect("create")
}

async fn row_unchanged(tree: &Tree, before: &NodeView) -> bool {
    tree.count(&format!(
        "SELECT count(*) FROM nodes WHERE id = '{}' AND name = '{}' AND seq = {} \
         AND updated_at = 'epoch'::timestamptz + {}::bigint * interval '1 microsecond'",
        before.id,
        before.name,
        before.seq,
        before.updated_at.as_unix_micros()
    ))
    .await
        == 1
}

/// `an_empty_update_returns_the_node_with_no_write_stamp_or_wake`,
/// `a_rename_to_the_exact_same_name_is_the_same_no_op`, `a_case_only_rename_is_still_a_change` and
/// `an_empty_update_still_answers_inactive_account_not_found_and_root` on one folder "Docs", in the order that
/// keeps each case's own premise: the two no-ops first (each read right after it ran), the case-only rename
/// next, the account guard last, with the same-name update the folder's name then makes ("DOCS").
#[tokio::test]
async fn update_node_no_ops_write_nothing_a_case_only_rename_changes_and_the_guard_runs_first() {
    // Arrange
    let tree = Tree::new().await;
    let folder = created(&tree, "Docs").await;
    let wakes = tree.notifier.subscribe(tree.account);
    let seq = tree.seq().await;

    // Act
    let empty = tree
        .service
        .update_node(tree.account, folder.id, None, None)
        .await
        .expect("an empty update succeeds");
    let empty_seq = tree.seq().await;
    let empty_unchanged = row_unchanged(&tree, &folder).await;
    let empty_wakes = wakes.notified_seq();
    let same = tree
        .service
        .update_node(tree.account, folder.id, Some("Docs"), None)
        .await
        .expect("a same-name rename succeeds");
    let same_seq = tree.seq().await;
    let same_unchanged = row_unchanged(&tree, &folder).await;
    let same_wakes = wakes.notified_seq();
    drop(wakes);
    let unknown = tree
        .service
        .update_node(tree.account, Uuid::new_v4(), None, None)
        .await;
    let root = tree
        .service
        .update_node(tree.account, tree.root, None, None)
        .await;
    let renamed = tree
        .service
        .update_node(tree.account, folder.id, Some("DOCS"), None)
        .await
        .expect("a case-only rename succeeds");
    let renamed_seq = tree.seq().await;
    tree.exec(&format!(
        "UPDATE accounts SET state = 'deleting' WHERE id = '{}'",
        tree.account
    ))
    .await;
    let inactive_before = tree.seq().await;
    let inactive = tree
        .service
        .update_node(tree.account, folder.id, Some("DOCS"), None)
        .await;
    let inactive_after = tree.seq().await;

    // Assert
    assert_eq!(
        empty, folder,
        "empty update: the node as it is, seq unchanged"
    );
    assert_eq!(empty_seq, seq, "empty update: no seq consumed");
    assert!(empty_unchanged, "empty update: no write");
    assert_eq!(empty_wakes, 0, "empty update: no notify");
    assert_eq!(same, folder, "same-name rename: the node as it is");
    assert_eq!(same_seq, seq, "same-name rename: no seq consumed");
    assert!(same_unchanged, "same-name rename: no write");
    assert_eq!(same_wakes, 0, "same-name rename: no notify");
    assert_eq!(
        (renamed.id, renamed.name.as_str()),
        (folder.id, "DOCS"),
        "case-only rename"
    );
    assert_eq!(renamed.seq, seq + 1, "case-only rename: the view's seq");
    assert_eq!(renamed_seq, seq + 1, "case-only rename: one seq consumed");
    assert!(
        matches!(inactive, Err(TreeServiceError::AccountNotActive)),
        "inactive account: {inactive:?}"
    );
    assert!(
        matches!(unknown, Err(TreeServiceError::NotFound)),
        "unknown node: {unknown:?}"
    );
    assert!(
        matches!(root, Err(TreeServiceError::IsRoot)),
        "root: {root:?}"
    );
    assert_eq!(inactive_after, inactive_before, "inactive account: seq");
    tree.finish().await;
}
