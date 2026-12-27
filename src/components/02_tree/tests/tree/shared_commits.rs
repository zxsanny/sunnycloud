//! AZ-4668 (AC-84 to AC-87): what a member of a share can save, who is named as the author and whose storage it uses.

use contracts::{
    EntryFailure, EntryResult, LiveFileLookup, PublishEntry, PublishOutcome, PublishResult,
    ShareRole, SharedScope, SharedTree, TreeCommit, TreeCommitError,
};
use uuid::Uuid;

use crate::tree::publish_support::{SIZE, actor, existing, new_file};
use crate::tree::shared_support::{World, share};

const MEMBER_LABEL: &str = "Mia";

async fn save(
    world: &World,
    scope: &SharedScope,
    entries: Vec<PublishEntry>,
) -> Result<Vec<EntryResult>, TreeCommitError> {
    let result = world
        .shared
        .publish(scope, MEMBER_LABEL, entries, Vec::new(), sc_testdb::START)
        .await?;
    match result {
        PublishResult::Published(results) => Ok(results),
        PublishResult::Replayed(_) => panic!("unexpected replay"),
    }
}

async fn blob(world: &World) -> Uuid {
    world.tree.blobs(1).await[0]
}

/// The outcome and the revision of a result that was published.
fn published(result: &EntryResult) -> (PublishOutcome, Uuid, Uuid) {
    match result {
        EntryResult::Published {
            outcome,
            node_id,
            revision_id,
            ..
        } => (*outcome, *node_id, *revision_id),
        failed @ EntryResult::Failed(_) => panic!("not published: {failed:?}"),
    }
}

async fn author(world: &World, revision: Uuid) -> Option<Uuid> {
    let mut admin = world.tree.fixture.db.admin().await;
    let author = sqlx::query_scalar("SELECT created_by FROM revisions WHERE id = $1")
        .bind(revision)
        .fetch_one(&mut admin)
        .await
        .expect("read the author");
    crate::tree::mutation_support::close(admin).await;
    author
}

async fn has_client_meta(world: &World, revision: Uuid) -> bool {
    world
        .tree
        .count(&format!(
            "SELECT count(*) FROM revisions WHERE id = '{revision}' AND client_meta IS NOT NULL"
        ))
        .await
        == 1
}

async fn is_live(world: &World, node: Uuid) -> bool {
    world
        .tree
        .count(&format!(
            "SELECT count(*) FROM nodes WHERE id = '{node}' AND deleted_at IS NULL"
        ))
        .await
        == 1
}

#[tokio::test]
async fn a_save_outside_the_shared_folder_fails_as_for_a_random_id_and_changes_nothing() {
    // Arrange
    let world = World::new().await;
    let files = [
        (world.secret, Some(world.secret_revision)),
        (world.vault_file, Some(world.vault_revision)),
        (world.foreign_file, None),
        (Uuid::new_v4(), None),
    ];
    let mut on_files = Vec::new();
    for (file, base) in files {
        on_files.push(existing(file, base, blob(&world).await));
    }
    let mut in_folders = Vec::new();
    for (_, folder) in world.outside() {
        in_folders.push(new_file(folder, "new.txt", blob(&world).await));
    }
    let before = world.rows().await;

    // Act
    let on_files = save(&world, &world.scope, on_files).await.expect("publish");
    let in_folders = save(&world, &world.scope, in_folders)
        .await
        .expect("publish");

    // Assert
    for result in on_files {
        assert_eq!(result, EntryResult::Failed(EntryFailure::NotFound));
    }
    for result in in_folders {
        assert_eq!(result, EntryResult::Failed(EntryFailure::ParentNotFound));
    }
    assert_eq!(world.rows().await, before);
    world.finish().await;
}

#[tokio::test]
async fn a_members_save_names_the_member_and_uses_the_owners_storage() {
    // Arrange
    let world = World::new().await;
    let (owner, member) = (world.tree.account, world.scope.member());
    let members_rows = world.tree.rows_of(member).await;
    world.tree.set_reserved(SIZE).await;
    let (used, _) = world.tree.quota().await;
    let mut added = new_file(world.sub, "from-mia.txt", blob(&world).await);
    added.revision.reserved_bytes = SIZE;
    let edit = existing(world.a, Some(world.a_revision), blob(&world).await);

    // Act
    let saved = save(&world, &world.scope, vec![added, edit])
        .await
        .expect("publish");
    let (created, _, added) = published(&saved[0]);
    let (updated, _, edited) = published(&saved[1]);
    let PublishResult::Published(own) = world
        .tree
        .service
        .publish(
            actor(owner),
            vec![existing(world.a, Some(edited), blob(&world).await)],
            Vec::new(),
            sc_testdb::START,
        )
        .await
        .expect("the owner saves")
    else {
        panic!("unexpected replay");
    };

    // Assert
    assert_eq!(
        (created, updated),
        (PublishOutcome::Created, PublishOutcome::Updated)
    );
    assert_eq!(author(&world, added).await, Some(member));
    assert_eq!(author(&world, edited).await, Some(member));
    assert_eq!(author(&world, published(&own[0]).2).await, None);
    assert_eq!(world.tree.quota().await, (used + SIZE, 0));
    assert_eq!(world.tree.rows_of(member).await, members_rows);
    world.finish().await;
}

#[tokio::test]
async fn a_member_writes_no_device_data_of_the_owner() {
    // Arrange
    let world = World::new().await;
    let meta = Some(r#"{"device":"owners-phone","asset_id":"7"}"#.to_owned());
    let mut theirs = new_file(world.sub, "from-mia.jpg", blob(&world).await);
    theirs.revision.client_meta = meta.clone();
    let mut own = new_file(world.sub, "own.jpg", blob(&world).await);
    own.revision.client_meta = meta;

    // Act
    let saved = save(&world, &world.scope, vec![theirs])
        .await
        .expect("publish");
    let PublishResult::Published(own) = world
        .tree
        .service
        .publish(
            actor(world.tree.account),
            vec![own],
            Vec::new(),
            sc_testdb::START,
        )
        .await
        .expect("the owner saves")
    else {
        panic!("unexpected replay");
    };

    // Assert
    assert!(!has_client_meta(&world, published(&saved[0]).2).await);
    assert!(has_client_meta(&world, published(&own[0]).2).await);
    world.finish().await;
}

#[tokio::test]
async fn a_save_on_an_old_revision_keeps_the_other_content_under_the_members_name() {
    // Arrange
    let world = World::new().await;
    let stale = existing(world.a, Some(world.a_old_revision), blob(&world).await);

    // Act
    let saved = save(&world, &world.scope, vec![stale])
        .await
        .expect("publish");

    // Assert
    let (PublishOutcome::ConflictCopied { copy_node }, file, revision) = published(&saved[0])
    else {
        panic!("a conflict copy expected: {saved:?}");
    };
    let copy = world
        .shared
        .get_node(&world.scope, copy_node)
        .await
        .expect("the copy lies in the shared folder");
    assert_eq!(file, world.a);
    assert!(copy.name.contains(MEMBER_LABEL), "{}", copy.name);
    assert_eq!(copy.current_revision_id, Some(world.a_revision));
    assert_eq!(author(&world, world.a_revision).await, None);
    assert_eq!(author(&world, revision).await, Some(world.scope.member()));
    world.finish().await;
}

#[tokio::test]
async fn a_save_brings_back_deleted_folders_below_the_shared_folder() {
    // Arrange
    let world = World::new().await;
    let edit = existing(world.lost, None, blob(&world).await);

    // Act
    let saved = save(&world, &world.scope, vec![edit])
        .await
        .expect("publish");

    // Assert
    assert_eq!(published(&saved[0]).0, PublishOutcome::Revived, "{saved:?}");
    assert!(is_live(&world, world.deleted).await);
    assert!(is_live(&world, world.lost).await);
    world.finish().await;
}

#[tokio::test]
async fn a_save_never_brings_back_the_shared_folder_or_a_folder_above_it() {
    for deleted_is_top in [true, false] {
        // Arrange
        let world = World::new().await;
        let gone = if deleted_is_top {
            world.top
        } else {
            world.outer
        };
        world
            .tree
            .service
            .delete_node(world.tree.account, gone, None)
            .await
            .expect("the owner deletes the folder");
        let entries = vec![
            existing(world.b, None, blob(&world).await),
            existing(world.lost, None, blob(&world).await),
            new_file(world.sub, "new.txt", blob(&world).await),
        ];
        let before = world.rows().await;

        // Act
        let saved = save(&world, &world.scope, entries).await.expect("publish");

        // Assert
        assert_eq!(
            saved,
            [
                EntryResult::Failed(EntryFailure::NotFound),
                EntryResult::Failed(EntryFailure::NotFound),
                EntryResult::Failed(EntryFailure::ParentNotFound),
            ]
        );
        assert_eq!(world.rows().await, before);
        world.finish().await;
    }
}

#[tokio::test]
async fn a_shared_file_takes_new_content_and_its_conflict_copy_stays_outside_the_share() {
    // Arrange
    let world = World::new().await;
    let member = world.scope.member();
    let scope = share(&world.tree, world.secret, member, ShareRole::Editor).await;
    let edit = existing(
        world.secret,
        Some(world.secret_revision),
        blob(&world).await,
    );
    let stale = existing(
        world.secret,
        Some(world.secret_revision),
        blob(&world).await,
    );

    // Act
    let edited = save(&world, &scope, vec![edit]).await.expect("publish");
    let conflicted = save(&world, &scope, vec![stale]).await.expect("publish");

    // Assert
    assert_eq!(published(&edited[0]).0, PublishOutcome::Updated);
    let (PublishOutcome::ConflictCopied { copy_node }, ..) = published(&conflicted[0]) else {
        panic!("a conflict copy expected: {conflicted:?}");
    };
    let copy = world.shared.resolve_live_file(&scope, copy_node).await;
    assert!(matches!(copy, Ok(LiveFileLookup::Gone)), "{copy:?}");
    assert!(is_live(&world, copy_node).await);
    let EntryResult::Published { conflict_copy, .. } = &conflicted[0] else {
        panic!("published: {conflicted:?}");
    };
    assert_eq!(
        *conflict_copy,
        Some(world.secret),
        "the member learns no id outside the share"
    );
    world.finish().await;
}

#[tokio::test]
async fn a_viewer_or_a_member_whose_share_ended_saves_nothing() {
    // Arrange
    let world = World::new().await;
    let share_id = world.scope.share_id();
    let (other, _) = world.tree.add_account().await;
    let viewer = share(&world.tree, world.top, other, ShareRole::Viewer).await;
    let mut entries = Vec::new();
    for _ in 0..3 {
        entries.push(vec![new_file(world.sub, "new.txt", blob(&world).await)]);
    }
    let [first, second, third] = <[_; 3]>::try_from(entries).expect("three saves");
    let before = world.rows().await;

    // Act
    let as_viewer = save(&world, &viewer, first).await;
    world
        .tree
        .exec(&format!(
            "UPDATE node_shares SET role = 'viewer' WHERE id = '{share_id}'"
        ))
        .await;
    let lowered = save(&world, &world.scope, second).await;
    world
        .tree
        .exec(&format!("DELETE FROM node_shares WHERE id = '{share_id}'"))
        .await;
    let ended = save(&world, &world.scope, third).await;

    // Assert
    assert!(
        matches!(as_viewer, Err(TreeCommitError::Forbidden)),
        "{as_viewer:?}"
    );
    assert!(
        matches!(lowered, Err(TreeCommitError::Forbidden)),
        "{lowered:?}"
    );
    assert!(matches!(ended, Err(TreeCommitError::NotFound)), "{ended:?}");
    assert_eq!(world.rows().await, before);
    world.finish().await;
}

#[tokio::test]
async fn a_revision_names_the_file_to_save_only_while_the_file_is_in_the_share() {
    // Arrange: b.txt lies in a folder that is deleted below the shared one.
    let world = World::new().await;
    let found = world.shared.resolve_live_file(&world.scope, world.b).await;
    let Ok(LiveFileLookup::Found(b)) = found else {
        panic!("b.txt is not live: {found:?}");
    };
    let b_revision = b.revision.expect("a revision").id;
    let delete = async |node| {
        world
            .tree
            .service
            .delete_node(world.tree.account, node, None)
            .await
            .expect("the owner deletes");
    };
    delete(world.sub).await;
    let file_of = async |revision| {
        world
            .shared
            .file_to_save(&world.scope, revision)
            .await
            .expect("answer")
    };

    // Act
    let inside = [
        file_of(world.a_revision).await,
        file_of(world.a_old_revision).await,
        file_of(b_revision).await,
    ];
    let outside = [
        file_of(world.secret_revision).await,
        file_of(world.vault_revision).await,
        file_of(Uuid::new_v4()).await,
    ];
    delete(world.top).await;
    let of_a_deleted_share = file_of(world.a_revision).await;

    // Assert
    assert_eq!(inside, [Some(world.a), Some(world.a), Some(world.b)]);
    assert_eq!(outside, [None; 3]);
    assert_eq!(of_a_deleted_share, None);
    world.finish().await;
}

#[tokio::test]
async fn every_base_names_the_shared_file_when_a_file_is_shared_on_its_own() {
    // Arrange
    let world = World::new().await;
    let member = world.scope.member();
    let scope = share(&world.tree, world.secret, member, ShareRole::Editor).await;
    let file_of = async |revision| {
        world
            .shared
            .file_to_save(&scope, revision)
            .await
            .expect("answer")
    };

    // Act
    let mut live = Vec::new();
    for revision in [world.secret_revision, world.a_revision, Uuid::new_v4()] {
        live.push(file_of(revision).await);
    }
    world
        .tree
        .service
        .delete_node(world.tree.account, world.secret, None)
        .await
        .expect("the owner deletes the file");
    let deleted = file_of(world.secret_revision).await;

    // Assert
    assert_eq!(live, [Some(world.secret); 3]);
    assert_eq!(deleted, None);
    world.finish().await;
}
