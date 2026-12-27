//! AC-2, AC-3: the unique name index arbitrates names among live siblings, and the revision foreign keys
//! restrict the blob and clear the current-revision pointer. Fixtures are written as the schema owner.

use sqlx::{Connection, PgConnection};
use uuid::Uuid;

use crate::tree::support::{
    Fixture, RevisionRow, account_with_root, blob, file_with_revision, node, node_row, refusal,
    revision,
};

const UNIQUE_VIOLATION: &str = "23505";
const FOREIGN_KEY_VIOLATION: &str = "23503";
const RESTRICT_VIOLATION: &str = "23001";

struct Folder {
    fixture: Fixture,
    conn: PgConnection,
    account: Uuid,
    docs: Uuid,
}

/// An account with a root and a live folder `Docs` under it.
async fn folder_docs() -> Folder {
    let fixture = Fixture::new().await;
    let mut conn = fixture.owner_conn().await;
    let account = Uuid::new_v4();
    let root = account_with_root(&mut conn, account).await;
    let docs = node(&mut conn, account, Some(root), "folder", "Docs")
        .await
        .expect("insert Docs");
    Folder {
        fixture,
        conn,
        account,
        docs,
    }
}

async fn finish(folder: Folder) {
    let Folder { fixture, conn, .. } = folder;
    conn.close().await.expect("close fixture connection");
    fixture.finish().await;
}

/// `second_live_child_with_the_same_name_key_is_a_unique_violation`,
/// `tombstoned_child_does_not_block_a_new_live_one` and `same_name_key_under_different_parents_is_allowed` on one
/// account: each case has its own parent folder under `Docs`, so no case sees another's children.
#[tokio::test]
async fn the_name_index_blocks_a_second_live_sibling_only() {
    // Arrange
    let mut folder = folder_docs().await;
    let mut parents = Vec::new();
    for name in [
        "duplicate",
        "tombstoned",
        "other-parent-a",
        "other-parent-b",
    ] {
        parents.push(
            node(
                &mut folder.conn,
                folder.account,
                Some(folder.docs),
                "folder",
                name,
            )
            .await
            .expect("a parent folder per case"),
        );
    }
    let (duplicate, tombstoned, other_a, other_b) =
        (parents[0], parents[1], parents[2], parents[3]);
    node(
        &mut folder.conn,
        folder.account,
        Some(duplicate),
        "file",
        "Report",
    )
    .await
    .expect("first live child");
    let old = node(
        &mut folder.conn,
        folder.account,
        Some(tombstoned),
        "file",
        "Report",
    )
    .await
    .expect("first live child of the tombstone case");
    sqlx::query("UPDATE nodes SET deleted_at = 'epoch'::timestamptz WHERE id = $1")
        .bind(old)
        .execute(&mut folder.conn)
        .await
        .expect("tombstone the child");
    node(
        &mut folder.conn,
        folder.account,
        Some(other_a),
        "file",
        "Report",
    )
    .await
    .expect("child of the first of two parents");

    // Act
    let second = node_row(
        &mut folder.conn,
        Uuid::new_v4(),
        folder.account,
        Some(duplicate),
        "file",
        "REPORT",
        "report",
    )
    .await;
    let live = node(
        &mut folder.conn,
        folder.account,
        Some(tombstoned),
        "file",
        "Report",
    )
    .await;
    let third_live = node(
        &mut folder.conn,
        folder.account,
        Some(tombstoned),
        "file",
        "Report",
    )
    .await;
    let sibling_parent = node(
        &mut folder.conn,
        folder.account,
        Some(other_b),
        "file",
        "Report",
    )
    .await;

    // Assert
    assert_eq!(
        refusal(second),
        (
            UNIQUE_VIOLATION.to_owned(),
            "nodes_parent_name_key".to_owned()
        ),
        "a second live child with the same name key"
    );
    live.expect("a live child with the freed name");
    assert_eq!(
        refusal(third_live).0,
        UNIQUE_VIOLATION,
        "the live child blocks a third one"
    );
    sibling_parent.expect("the same name under another parent");
    finish(folder).await;
}

/// `deleting_the_blob_of_a_revision_is_refused_and_deleting_the_revision_clears_the_pointer`,
/// `deleted_revision_unblocks_the_blob`, `pointer_to_a_revision_is_checked_at_commit_not_at_the_statement` and
/// `pointer_to_a_missing_revision_is_refused_at_commit` on one account: each case has its own file name, and the
/// commit that must fail comes last.
#[tokio::test]
async fn blob_and_revision_keys_restrict_the_blob_clear_the_pointer_and_resolve_it_at_commit() {
    // Arrange
    let mut folder = folder_docs().await;
    let (file, revision_id, blob_id) =
        file_with_revision(&mut folder.conn, folder.account, folder.docs, "a.txt").await;
    let (_, unblock_revision, unblock_blob) =
        file_with_revision(&mut folder.conn, folder.account, folder.docs, "unblock.txt").await;
    let (pointer_file, pointer_revision, pointer_blob) =
        (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    blob(&mut folder.conn, pointer_blob, folder.account).await;

    // Act
    let delete_blob = sqlx::query("DELETE FROM blobs WHERE id = $1")
        .bind(blob_id)
        .execute(&mut folder.conn)
        .await;
    let delete_revision = sqlx::query("DELETE FROM revisions WHERE id = $1")
        .bind(revision_id)
        .execute(&mut folder.conn)
        .await
        .expect("delete the revision");
    let pointer: Option<Uuid> =
        sqlx::query_scalar("SELECT current_revision_id FROM nodes WHERE id = $1")
            .bind(file)
            .fetch_one(&mut folder.conn)
            .await
            .expect("read the pointer");
    let blobs_left: i64 = sqlx::query_scalar("SELECT count(*) FROM blobs WHERE id = $1")
        .bind(blob_id)
        .fetch_one(&mut folder.conn)
        .await
        .expect("count the blob");
    sqlx::query("DELETE FROM revisions WHERE id = $1")
        .bind(unblock_revision)
        .execute(&mut folder.conn)
        .await
        .expect("delete the revision of the unblock case");
    let delete_unblocked_blob = sqlx::query("DELETE FROM blobs WHERE id = $1")
        .bind(unblock_blob)
        .execute(&mut folder.conn)
        .await
        .expect("delete the blob");
    let mut tx = folder.conn.begin().await.expect("begin");
    sqlx::query(
        "INSERT INTO nodes (id, account_id, parent_id, kind, name, name_key, name_key_version, current_revision_id, created_at, updated_at) \
         VALUES ($1, $2, $3, 'file', 'b.txt', 'b.txt', 1, $4, 'epoch'::timestamptz, 'epoch'::timestamptz)",
    )
    .bind(pointer_file)
    .bind(folder.account)
    .bind(folder.docs)
    .bind(pointer_revision)
    .execute(&mut *tx)
    .await
    .expect("the pointer may lead the revision inside a transaction");
    revision(
        &mut tx,
        &RevisionRow {
            id: pointer_revision,
            ..RevisionRow::new(folder.account, pointer_file, pointer_blob)
        },
    )
    .await
    .expect("the revision follows");
    let pointer_commit = tx.commit().await;
    let mut missing_tx = folder.conn.begin().await.expect("begin");
    sqlx::query(
        "INSERT INTO nodes (id, account_id, parent_id, kind, name, name_key, name_key_version, current_revision_id, created_at, updated_at) \
         VALUES ($1, $2, $3, 'file', 'c.txt', 'c.txt', 1, $4, 'epoch'::timestamptz, 'epoch'::timestamptz)",
    )
    .bind(Uuid::new_v4())
    .bind(folder.account)
    .bind(folder.docs)
    .bind(Uuid::new_v4())
    .execute(&mut *missing_tx)
    .await
    .expect("the statement itself passes");
    let missing_commit = missing_tx.commit().await;

    // Assert
    assert_eq!(
        refusal(delete_blob).0,
        RESTRICT_VIOLATION,
        "deleting the blob of a revision"
    );
    assert_eq!(delete_revision.rows_affected(), 1, "deleting the revision");
    assert_eq!(pointer, None, "the pointer is cleared");
    assert_eq!(blobs_left, 1, "the blob stays");
    assert_eq!(
        delete_unblocked_blob.rows_affected(),
        1,
        "a deleted revision unblocks the blob"
    );
    pointer_commit.expect("the pointer resolves at commit");
    assert_eq!(
        refusal(missing_commit).0,
        FOREIGN_KEY_VIOLATION,
        "a pointer to a missing revision is refused at commit"
    );
    finish(folder).await;
}
