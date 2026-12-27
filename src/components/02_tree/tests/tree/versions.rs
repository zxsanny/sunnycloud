//! The version history (ADR-026, AZ-4792): what is listed, a restore and its undo, the quota, and who may do it.

use contracts::{FileVersion, FileVersions as _, ShareRole, VersionCaller, VersionError};
use uuid::Uuid;

use crate::tree::restore_support::{R1_SIZE, R2_SIZE, Restore, TwoRevisions, hours_ago};
use crate::tree::shared_support::share;
use crate::tree::usage_support::edit_sized;

const LIMIT: u32 = 10;

/// `(current, earlier)` revision ids as the caller sees them.
async fn listed(
    at: &Restore,
    caller: &VersionCaller,
    node: Uuid,
) -> Result<(Uuid, Vec<Uuid>), VersionError> {
    let page = at.restore.list_versions(caller, node, None, LIMIT).await?;
    Ok((page.current.revision_id, ids(&page.earlier)))
}

fn ids(versions: &[FileVersion]) -> Vec<Uuid> {
    versions.iter().map(|version| version.revision_id).collect()
}

async fn limit_quota(at: &Restore, bytes: i64) {
    at.tree
        .exec(&format!(
            "UPDATE quota SET limit_bytes = {bytes} WHERE account_id = '{}'",
            at.tree.account
        ))
        .await;
}

/// The current revision replaced once more, one hour ago.
async fn third(at: &Restore, file: &TwoRevisions, size: i64) -> Uuid {
    let blob = at.blob_with_file().await;
    let entry = edit_sized(file.node, Some(file.r2), blob, size);
    at.publish_at(entry, hours_ago(1)).await.2
}

#[tokio::test]
async fn the_history_names_the_current_version_and_the_kept_ones_newest_first() {
    // Arrange
    let at = Restore::new().await;
    let owner = VersionCaller::Owner(at.tree.account);
    let file = at.two_revisions(at.tree.root, "a.txt").await;
    let r3 = third(&at, &file, 7).await;

    // Act
    let all = at
        .restore
        .list_versions(&owner, file.node, None, LIMIT)
        .await
        .expect("list");
    let first = at
        .restore
        .list_versions(&owner, file.node, None, 1)
        .await
        .expect("first page");
    let rest = at
        .restore
        .list_versions(&owner, file.node, first.next.as_deref(), 1)
        .await
        .expect("second page");

    // Assert
    assert_eq!(all.current.revision_id, r3);
    assert_eq!((all.current.size, all.current.kept_until), (7, None));
    assert_eq!(ids(&all.earlier), [file.r2, file.r1]);
    assert!(
        all.earlier
            .iter()
            .all(|version| version.kept_until.is_some())
    );
    assert_eq!(all.next, None);
    assert_eq!(ids(&first.earlier), [file.r2]);
    assert_eq!((ids(&rest.earlier), rest.next), (vec![file.r1], None));
    at.finish().await;
}

#[tokio::test]
async fn a_version_past_its_time_is_neither_listed_nor_restored() {
    // Arrange
    let at = Restore::new().await;
    let owner = VersionCaller::Owner(at.tree.account);
    let file = at.two_revisions(at.tree.root, "a.txt").await;
    at.tree
        .exec(&format!(
            "UPDATE blob_gc SET due_at = 'epoch' WHERE blob_id = '{}'",
            file.blob1
        ))
        .await;

    // Act
    let seen = listed(&at, &owner, file.node).await.expect("list");
    let restored = at.restore.restore_version(&owner, file.node, file.r1).await;

    // Assert
    assert_eq!(seen, (file.r2, vec![]));
    assert!(
        matches!(restored, Err(VersionError::NotFound)),
        "{restored:?}"
    );
    at.finish().await;
}

#[tokio::test]
async fn a_restore_swaps_the_versions_and_can_be_undone() {
    // Arrange
    let at = Restore::new().await;
    let owner = VersionCaller::Owner(at.tree.account);
    let file = at.two_revisions(at.tree.root, "a.txt").await;
    let (used, _) = at.tree.quota().await;
    let seq = at.tree.seq().await;

    // Act
    at.restore
        .restore_version(&owner, file.node, file.r1)
        .await
        .expect("restore");
    let after = listed(&at, &owner, file.node).await.expect("list");
    let used_after = at.tree.quota().await.0;
    let seq_after = at.tree.seq().await;
    let first_queued = at.tree.gc_row(file.blob1).await;
    at.restore
        .restore_version(&owner, file.node, file.r2)
        .await
        .expect("undo");

    // Assert
    assert_eq!(after, (file.r1, vec![file.r2]));
    assert_eq!(used_after, used + R1_SIZE - R2_SIZE);
    assert_eq!(seq_after, seq + 1, "the devices are told once");
    assert_eq!(first_queued, None, "the restored content is kept");
    let undone = listed(&at, &owner, file.node).await.expect("list");
    assert_eq!(undone, (file.r2, vec![file.r1]));
    assert_eq!(at.tree.quota().await.0, used);
    assert_eq!(at.tree.live_bytes().await, used);
    at.finish().await;
}

#[tokio::test]
async fn restoring_the_current_version_changes_nothing() {
    // Arrange
    let at = Restore::new().await;
    let owner = VersionCaller::Owner(at.tree.account);
    let file = at.two_revisions(at.tree.root, "a.txt").await;
    let before = at.snapshot().await;

    // Act
    let restored = at.restore.restore_version(&owner, file.node, file.r2).await;

    // Assert
    assert!(restored.is_ok(), "{restored:?}");
    assert_eq!(at.snapshot().await, before);
    at.finish().await;
}

#[tokio::test]
async fn only_the_growth_must_fit_the_quota() {
    // Arrange
    let at = Restore::new().await;
    let owner = VersionCaller::Owner(at.tree.account);
    let file = at.two_revisions(at.tree.root, "a.txt").await;
    third(&at, &file, R1_SIZE).await;
    limit_quota(&at, R2_SIZE - 1).await;
    let before = at.snapshot().await;

    // Act
    let refused = at.restore.restore_version(&owner, file.node, file.r2).await;
    let unchanged = at.snapshot().await == before;
    limit_quota(&at, R2_SIZE).await;
    let fits = at.restore.restore_version(&owner, file.node, file.r2).await;
    limit_quota(&at, 1).await;
    let smaller = at.restore.restore_version(&owner, file.node, file.r1).await;

    // Assert
    let needed = R2_SIZE - R1_SIZE;
    assert!(
        matches!(refused, Err(VersionError::QuotaExceeded { needed: n, .. }) if n == needed),
        "{refused:?}"
    );
    assert!(unchanged);
    assert!(fits.is_ok(), "{fits:?}");
    assert!(
        smaller.is_ok(),
        "a smaller version always fits: {smaller:?}"
    );
    at.finish().await;
}

#[tokio::test]
async fn a_version_of_another_file_or_of_a_deleted_file_is_not_found() {
    // Arrange
    let at = Restore::new().await;
    let owner = VersionCaller::Owner(at.tree.account);
    let folder = at.tree.folder(at.tree.root, "docs").await;
    let file = at.two_revisions(at.tree.root, "a.txt").await;
    let other = at.two_revisions(at.tree.root, "b.txt").await;
    let deleted = at.two_revisions(at.tree.root, "c.txt").await;
    let below = at.two_revisions(folder, "d.txt").await;
    at.delete(deleted.node).await;
    at.delete(folder).await;
    let before = at.snapshot().await;

    // Act
    let mut results = Vec::new();
    for (node, revision) in [
        (file.node, other.r1),
        (file.node, Uuid::new_v4()),
        (deleted.node, deleted.r1),
        (below.node, below.r1),
        (at.tree.root, file.r1),
    ] {
        results.push(at.restore.restore_version(&owner, node, revision).await);
        results.push(
            at.restore
                .get_version(&owner, node, revision)
                .await
                .map(|_| ()),
        );
    }

    // Assert
    for result in results {
        assert!(matches!(result, Err(VersionError::NotFound)), "{result:?}");
    }
    assert_eq!(at.snapshot().await, before);
    at.finish().await;
}

#[tokio::test]
async fn an_editor_of_a_share_restores_inside_it_and_a_viewer_never() {
    // Arrange
    let at = Restore::new().await;
    let folder = at.tree.folder(at.tree.root, "shared").await;
    let file = at.two_revisions(folder, "a.txt").await;
    let private = at.two_revisions(at.tree.root, "private.txt").await;
    let (editor, _) = at.tree.add_account().await;
    let (viewer, _) = at.tree.add_account().await;
    let editor = VersionCaller::Member(share(&at.tree, folder, editor, ShareRole::Editor).await);
    let viewer = VersionCaller::Member(share(&at.tree, folder, viewer, ShareRole::Viewer).await);

    // Act
    let seen = listed(&at, &editor, file.node).await;
    let restored = at
        .restore
        .restore_version(&editor, file.node, file.r1)
        .await;
    let outside = at
        .restore
        .restore_version(&editor, private.node, private.r1)
        .await;
    let outside_list = listed(&at, &editor, private.node).await;
    let viewed = listed(&at, &viewer, file.node).await;
    let by_viewer = at
        .restore
        .restore_version(&viewer, file.node, file.r2)
        .await;

    // Assert
    assert_eq!(seen.expect("list"), (file.r2, vec![file.r1]));
    assert!(restored.is_ok(), "{restored:?}");
    assert_eq!(at.node(file.node).await.3, Some(file.r1));
    assert!(
        matches!(outside, Err(VersionError::NotFound)),
        "{outside:?}"
    );
    assert!(matches!(outside_list, Err(VersionError::NotFound)));
    assert!(matches!(viewed, Err(VersionError::Forbidden)));
    assert!(matches!(by_viewer, Err(VersionError::Forbidden)));
    at.finish().await;
}

#[tokio::test]
async fn an_editor_whose_share_ended_or_was_lowered_meanwhile_restores_nothing() {
    // Arrange
    let at = Restore::new().await;
    let folder = at.tree.folder(at.tree.root, "shared").await;
    let file = at.two_revisions(folder, "a.txt").await;
    let (member, _) = at.tree.add_account().await;
    let scope = share(&at.tree, folder, member, ShareRole::Editor).await;
    let caller = VersionCaller::Member(scope);
    let id = scope.share_id();

    // Act
    at.tree
        .exec(&format!(
            "UPDATE node_shares SET role = 'viewer' WHERE id = '{id}'"
        ))
        .await;
    let lowered = at
        .restore
        .restore_version(&caller, file.node, file.r1)
        .await;
    at.tree
        .exec(&format!("DELETE FROM node_shares WHERE id = '{id}'"))
        .await;
    let ended = at
        .restore
        .restore_version(&caller, file.node, file.r1)
        .await;

    // Assert
    assert!(
        matches!(lowered, Err(VersionError::Forbidden)),
        "{lowered:?}"
    );
    assert!(matches!(ended, Err(VersionError::NotFound)), "{ended:?}");
    assert_eq!(at.node(file.node).await.3, Some(file.r2));
    at.finish().await;
}
