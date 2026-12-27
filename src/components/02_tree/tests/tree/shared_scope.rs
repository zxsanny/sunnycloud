//! AZ-4667 (AC-84, AC-85, AC-86, AC-89): what a member of a share can read and change. Row-level security runs as
//! the owner here, so these checks are the only barrier to the owner's other files.

use contracts::{
    LiveFileLookup, NodeState, NodeView, ShareRole, SharedScope, SharedTree, TreeReaderError,
    TreeService, TreeServiceError,
};
use sqlx::Connection;
use uuid::Uuid;

use crate::tree::mutation_support::close;
use crate::tree::shared_support::{World, share};

fn names(items: &[NodeView]) -> Vec<&str> {
    items.iter().map(|item| item.name.as_str()).collect()
}

/// The answers of every change on `node`, as text: rename, move into the shared folder, delete, and a new folder in
/// it.
async fn changes(world: &World, scope: &SharedScope, node: Uuid) -> Vec<String> {
    let tree = &world.shared;
    let renamed = tree.update_node(scope, node, Some("renamed"), None).await;
    let moved = tree.update_node(scope, node, None, Some(world.sub)).await;
    let deleted = tree.delete_node(scope, node, None).await;
    let created = tree.create_folder(scope, node, "new").await;
    vec![
        format!("{renamed:?}"),
        format!("{moved:?}"),
        format!("{deleted:?}"),
        format!("{created:?}"),
    ]
}

#[tokio::test]
async fn a_member_reads_the_shared_folder_and_what_lies_below_it_without_the_vault() {
    // Arrange
    let world = World::new().await;
    let (tree, scope) = (&world.shared, &world.scope);

    // Act
    let top = tree.get_node(scope, world.top).await.expect("the top");
    let inner = tree.get_node(scope, world.b).await.expect("a nested file");
    let page = tree
        .list_children(scope, world.top, None, 0)
        .await
        .expect("list the top");
    let first = tree
        .list_children(scope, world.top, None, 1)
        .await
        .expect("first page");
    let second = tree
        .list_children(scope, world.top, first.next.as_deref(), 1)
        .await
        .expect("second page");
    let folders = tree
        .list_folders(scope, world.top, None, 0)
        .await
        .expect("the folders of the top");
    let file = tree
        .resolve_live_file(scope, world.a)
        .await
        .expect("resolve a file");
    let revision = tree
        .get_revision(scope, world.a_revision)
        .await
        .expect("the current revision");
    let tops = tree
        .live_tops(&[
            (world.tree.account, world.top),
            (world.tree.account, world.lost),
            (Uuid::new_v4(), world.private),
        ])
        .await
        .expect("describe the tops");

    // Assert
    assert_eq!(
        top.parent_id, None,
        "the parent of the shared folder is private"
    );
    assert_eq!(top.state, NodeState::Live);
    assert_eq!(inner.parent_id, Some(world.sub));
    assert_eq!(names(&page.items), ["a.txt", "sub"]);
    assert_eq!(page.next, None);
    assert_eq!(names(&first.items), ["a.txt"]);
    assert_eq!(first.next.as_deref(), Some("a.txt"));
    assert_eq!(names(&second.items), ["sub"]);
    assert_eq!(second.next, None, "the vault is not counted as a next page");
    assert_eq!(names(&folders.items), ["sub"], "no file and no vault");
    assert_eq!(folders.next, None);
    let LiveFileLookup::Found(file) = file else {
        panic!("the file is in the share");
    };
    let current = file.revision.expect("a file has a revision");
    assert_eq!(current.id, world.a_revision);
    assert_eq!(current.client_meta, None, "the owner's device is not shown");
    assert_eq!(revision.client_meta, None);
    assert_eq!(names(&tops), ["shared"]);
    assert_eq!(tops[0].parent_id, None);
    world.finish().await;
}

#[tokio::test]
async fn everything_outside_the_shared_folder_answers_as_a_random_id_and_nothing_changes() {
    // Arrange
    let world = World::new().await;
    let (tree, scope) = (&world.shared, &world.scope);
    let before = world.rows().await;

    // Act
    let mut answers = Vec::new();
    for (what, node) in world.outside() {
        let mut given = vec![
            format!("{:?}", tree.get_node(scope, node).await),
            format!("{:?}", tree.list_children(scope, node, None, 0).await),
            format!("{:?}", tree.resolve_live_file(scope, node).await),
            format!(
                "{:?}",
                tree.update_node(scope, world.a, None, Some(node)).await
            ),
            format!("{:?}", tree.list_folders(scope, node, None, 0).await),
        ];
        given.extend(changes(&world, scope, node).await);
        answers.push((what, given));
    }
    let mut revisions = Vec::new();
    for revision in [
        world.secret_revision,
        world.vault_revision,
        world.a_old_revision,
        Uuid::new_v4(),
    ] {
        revisions.push(tree.get_revision(scope, revision).await);
    }

    // Assert
    let (_, random) = answers.last().expect("the random id is last").clone();
    assert_eq!(random[2], "Ok(Gone)");
    for (index, answer) in random.iter().enumerate().filter(|(index, _)| *index != 2) {
        assert_eq!(answer, "Err(NotFound)", "answer {index} to a random id");
    }
    for (what, given) in &answers {
        assert_eq!(given, &random, "{what}");
    }
    for revision in &revisions {
        assert!(
            matches!(revision, Err(TreeReaderError::NotFound)),
            "{revision:?}"
        );
    }
    assert_eq!(world.rows().await, before);
    world.finish().await;
}

#[tokio::test]
async fn an_editor_changes_what_lies_below_the_shared_folder_in_the_owners_tree() {
    // Arrange
    let world = World::new().await;
    let (tree, scope) = (&world.shared, &world.scope);
    let owner = world.tree.account;

    // Act
    let made = tree
        .create_folder(scope, world.sub, "new")
        .await
        .expect("new folder");
    let renamed = tree
        .update_node(scope, world.b, Some("c.txt"), None)
        .await
        .expect("rename");
    let moved = tree
        .update_node(scope, world.a, None, Some(made.id))
        .await
        .expect("move");
    let stale = tree
        .delete_node(scope, world.a, Some(world.a_old_revision))
        .await;
    tree.delete_node(scope, world.a, Some(world.a_revision))
        .await
        .expect("delete");

    // Assert
    assert_eq!(made.parent_id, Some(world.sub));
    assert_eq!(renamed.name, "c.txt");
    assert_eq!(moved.parent_id, Some(made.id));
    assert!(
        matches!(stale, Err(TreeServiceError::EditedSince { .. })),
        "{stale:?}"
    );
    let path = world
        .tree
        .service
        .resolve_path(owner, "outer/shared/sub/c.txt")
        .await
        .expect("the owner sees the change");
    assert_eq!(path, world.b);
    world.finish().await;
}

#[tokio::test]
async fn a_viewer_changes_nothing_and_learns_nothing_from_the_refusal() {
    // Arrange
    let world = World::new().await;
    let (member, _) = world.tree.add_account().await;
    let scope = share(&world.tree, world.top, member, ShareRole::Viewer).await;
    let before = world.rows().await;

    // Act
    let mut answers = Vec::new();
    for node in [world.b, world.top, world.secret, Uuid::new_v4()] {
        answers.extend(changes(&world, &scope, node).await);
    }
    let read = world.shared.get_node(&scope, world.b).await;

    // Assert
    for answer in &answers {
        assert_eq!(answer, "Err(Forbidden)");
    }
    assert_eq!(read.expect("a viewer reads").name, "b.txt");
    assert_eq!(world.rows().await, before);
    world.finish().await;
}

#[tokio::test]
async fn the_shared_folder_itself_is_not_renamed_moved_or_deleted() {
    // Arrange
    let world = World::new().await;
    let (tree, scope) = (&world.shared, &world.scope);
    let before = world.rows().await;

    // Act
    let answers = [
        tree.update_node(scope, world.top, Some("mine"), None)
            .await
            .map(drop),
        tree.update_node(scope, world.top, None, Some(world.sub))
            .await
            .map(drop),
        tree.delete_node(scope, world.top, None).await,
    ];

    // Assert
    for answer in &answers {
        assert!(
            matches!(answer, Err(TreeServiceError::Forbidden)),
            "{answer:?}"
        );
    }
    assert_eq!(world.rows().await, before);
    world.finish().await;
}

#[tokio::test]
async fn a_folder_that_holds_a_vault_is_neither_deleted_nor_moved_by_a_member() {
    // Arrange
    let world = World::new().await;
    let owner = world.tree.account;
    let holder = world
        .tree
        .service
        .create_folder(owner, world.top, "holder")
        .await
        .expect("holder")
        .id;
    world
        .tree
        .service
        .update_node(owner, world.vault, None, Some(holder))
        .await
        .expect("the owner moves the vault");
    let (tree, scope) = (&world.shared, &world.scope);

    // Act
    let moved = tree.update_node(scope, holder, None, Some(world.sub)).await;
    let deleted = tree.delete_node(scope, holder, None).await;
    let renamed = tree.update_node(scope, holder, Some("box"), None).await;

    // Assert
    assert!(
        matches!(moved, Err(TreeServiceError::VaultBoundary)),
        "{moved:?}"
    );
    assert!(
        matches!(deleted, Err(TreeServiceError::VaultBoundary)),
        "{deleted:?}"
    );
    assert_eq!(renamed.expect("a rename leaves the vault").name, "box");
    world.finish().await;
}

#[tokio::test]
async fn a_scope_opened_before_the_share_ended_or_changed_writes_nothing() {
    // Arrange
    let world = World::new().await;
    let share_id = world.scope.share_id();
    let owner = world.tree.account;
    let before = world.rows().await;

    // Act
    world
        .tree
        .exec(&format!(
            "UPDATE node_shares SET role = 'viewer' WHERE id = '{share_id}'"
        ))
        .await;
    let as_viewer = changes(&world, &world.scope, world.b).await;
    world
        .tree
        .exec(&format!(
            "UPDATE node_shares SET role = 'editor' WHERE id = '{share_id}'"
        ))
        .await;
    world
        .tree
        .exec(&format!(
            "UPDATE accounts SET state = 'disabled' WHERE id = '{owner}'"
        ))
        .await;
    let owner_disabled = changes(&world, &world.scope, world.b).await;
    world
        .tree
        .exec(&format!(
            "UPDATE accounts SET state = 'active' WHERE id = '{owner}'"
        ))
        .await;
    world
        .tree
        .exec(&format!("DELETE FROM node_shares WHERE id = '{share_id}'"))
        .await;
    let ended = changes(&world, &world.scope, world.b).await;

    // Assert
    assert_eq!(as_viewer, ["Err(Forbidden)"; 4]);
    assert_eq!(owner_disabled, ["Err(NotFound)"; 4]);
    assert_eq!(ended, ["Err(NotFound)"; 4]);
    assert_eq!(world.rows().await, before);
    world.finish().await;
}

#[tokio::test]
async fn a_deleted_shared_folder_or_a_deleted_folder_above_it_ends_the_reach() {
    for deleted_is_top in [true, false] {
        // Arrange
        let world = World::new().await;
        let (tree, scope) = (&world.shared, &world.scope);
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
        let before = world.rows().await;

        // Act
        let read = tree.get_node(scope, world.b).await;
        let top = tree.get_node(scope, world.top).await;
        let revision = tree.get_revision(scope, world.a_revision).await;
        let changed = changes(&world, scope, world.b).await;
        let top_changed = tree.delete_node(scope, world.top, None).await;
        let tops = tree
            .live_tops(&[(world.tree.account, world.top)])
            .await
            .expect("describe the top");

        // Assert
        assert!(matches!(read, Err(TreeReaderError::NotFound)), "{read:?}");
        assert!(matches!(top, Err(TreeReaderError::NotFound)), "{top:?}");
        assert!(
            matches!(revision, Err(TreeReaderError::NotFound)),
            "{revision:?}"
        );
        assert_eq!(changed, ["Err(NotFound)"; 4]);
        assert!(
            matches!(top_changed, Err(TreeServiceError::NotFound)),
            "{top_changed:?}"
        );
        assert!(tops.is_empty());
        assert_eq!(world.rows().await, before);
        world.finish().await;
    }
}

/// The owner's move holds the account lock; the member's change waits for it and then sees the new place.
#[tokio::test]
async fn a_change_that_waited_for_the_owners_move_out_of_the_share_is_refused() {
    // Arrange
    let world = World::new().await;
    let mut holder = world.tree.fixture.owner_conn().await;
    let mut held = holder.begin().await.expect("begin the owner's move");
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('sunnycloud.account:' || $1::text, 0))",
    )
    .bind(world.tree.account)
    .execute(&mut *held)
    .await
    .expect("hold the account lock");
    sqlx::query("UPDATE nodes SET parent_id = $1 WHERE id = $2")
        .bind(world.private)
        .bind(world.sub)
        .execute(&mut *held)
        .await
        .expect("move the folder out");

    // Act
    let (created, ()) = tokio::join!(
        world.shared.create_folder(&world.scope, world.sub, "late"),
        async {
            world.tree.wait_for_a_blocked_advisory_lock().await;
            held.commit().await.expect("commit the move");
        }
    );

    // Assert
    assert!(
        matches!(created, Err(TreeServiceError::NotFound)),
        "{created:?}"
    );
    close(holder).await;
    world.finish().await;
}
