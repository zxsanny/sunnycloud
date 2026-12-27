//! AZ-4674 (AC-86, AC-89): what the page of an open shared folder is told. The owner's feed holds every change of the
//! owner, so these checks decide whether a member hears about private files.

use std::sync::Arc;

use contracts::{FolderChanges, FolderWatch, FolderWatchError, ShareRole, SharedTree, TreeCommit};
use sunnycloud_sharing::PgShareGuard;
use sunnycloud_tree::PgSharedTree;
use uuid::Uuid;

use crate::tree::mutation_support::Tree;
use crate::tree::publish_support::{actor, new_file};
use crate::tree::reader_support::{publish_file, reader};
use crate::tree::shared_support::{World, make, make_vault, share};

fn over(tree: &Tree) -> PgSharedTree {
    PgSharedTree::new(
        Arc::new(reader(tree, 1000)),
        tree.service.clone(),
        Arc::new(PgShareGuard),
    )
}

async fn watch(world: &World, folder: Uuid) -> FolderWatch {
    world
        .shared
        .watch_folder(&world.scope, folder)
        .await
        .expect("open the folder")
}

async fn changes(world: &World, watch: &mut FolderWatch) -> FolderChanges {
    world
        .shared
        .folder_changes(&world.scope, watch)
        .await
        .expect("read the changes")
}

/// The names that are told as present and the ids that are told as gone.
fn told(changes: &FolderChanges) -> (Vec<&str>, Vec<Uuid>) {
    (
        changes.here.iter().map(|item| item.name.as_str()).collect(),
        changes.gone.iter().map(|(id, _)| *id).collect(),
    )
}

/// A change of the owner: a new name, a new folder, or both.
async fn update(world: &World, node: Uuid, name: Option<&str>, parent: Option<Uuid>) {
    world
        .tree
        .service
        .update_node(world.tree.account, node, name, parent)
        .await
        .expect("the owner's change");
}

async fn delete(world: &World, node: Uuid) {
    world
        .tree
        .service
        .delete_node(world.tree.account, node, None)
        .await
        .expect("the owner's delete");
}

async fn add(world: &World, parent: Uuid, name: &str) -> Uuid {
    publish_file(&world.tree, world.tree.account, parent, name)
        .await
        .0
}

#[tokio::test]
async fn a_page_is_told_what_happens_in_its_folder_and_nothing_about_the_rest() {
    // Arrange
    let world = World::new().await;
    let mut page = watch(&world, world.top).await;
    let mut listed: Vec<Uuid> = page.items.keys().copied().collect();
    listed.sort_unstable();
    let mut expected = vec![world.a, world.sub];
    expected.sort_unstable();

    // Act
    update(&world, world.secret, Some("renamed secret"), None).await;
    add(&world, world.private, "private.txt").await;
    update(&world, world.outer, Some("renamed parent"), None).await;
    update(&world, world.vault, Some("renamed vault"), None).await;
    add(&world, world.sub, "deeper.txt").await;
    delete(&world, world.private).await;
    let elsewhere = changes(&world, &mut page).await;
    let new = add(&world, world.top, "new.txt").await;
    update(&world, world.a, Some("renamed.txt"), None).await;
    delete(&world, world.sub).await;
    let inside = changes(&world, &mut page).await;
    let seen = world.shared.get_node(&world.scope, new).await;
    let later = changes(&world, &mut page).await;

    // Assert
    assert_eq!(listed, expected, "the vault is not in the picture");
    assert_eq!(elsewhere, FolderChanges::default());
    assert_eq!(
        told(&inside),
        (vec!["new.txt", "renamed.txt"], vec![world.sub])
    );
    assert_eq!(inside.here[0], seen.expect("the new file"));
    assert!(
        inside.here[0]
            .content_hash
            .is_some_and(|hash| page.holds(hash))
    );
    assert_eq!(later, FolderChanges::default(), "each change is told once");
    world.finish().await;
}

#[tokio::test]
async fn an_item_that_leaves_the_folder_is_told_as_gone_and_never_named_again() {
    // Arrange
    let world = World::new().await;
    let mut page = watch(&world, world.top).await;

    // Act
    update(&world, world.a, Some("secret name"), Some(world.private)).await;
    let left = changes(&world, &mut page).await;
    update(&world, world.a, Some("another secret name"), None).await;
    let afterwards = changes(&world, &mut page).await;
    update(&world, world.secret, None, Some(world.top)).await;
    let moved_in = changes(&world, &mut page).await;

    // Assert
    assert_eq!(told(&left), (vec![], vec![world.a]));
    assert_eq!(afterwards, FolderChanges::default());
    assert_eq!(told(&moved_in), (vec!["secret.txt"], vec![]));
    world.finish().await;
}

#[tokio::test]
async fn an_item_that_came_and_went_is_told_as_gone_only_when_it_was_deleted_in_the_folder() {
    // Arrange
    let world = World::new().await;
    let mut page = watch(&world, world.top).await;

    // Act: the page may have listed an item before this call.
    let deleted_here = add(&world, world.top, "brief.txt").await;
    delete(&world, deleted_here).await;
    let moved_away = add(&world, world.top, "secret plan.txt").await;
    update(&world, moved_away, None, Some(world.private)).await;
    let deleted_elsewhere = add(&world, world.private, "private.txt").await;
    delete(&world, deleted_elsewhere).await;
    let seen = changes(&world, &mut page).await;

    // Assert
    assert_eq!(told(&seen), (vec![], vec![deleted_here]));
    world.finish().await;
}

#[tokio::test]
async fn a_folder_that_becomes_a_vault_is_told_as_gone_once() {
    // Arrange
    let tree = Tree::new().await;
    let top = make(&tree, tree.root, "shared").await;
    let secret = make(&tree, top, "Secret").await;
    let (member, _) = tree.add_account().await;
    let scope = share(&tree, top, member, ShareRole::Viewer).await;
    let shared = over(&tree);
    let mut page = shared.watch_folder(&scope, top).await.expect("open");

    // Act
    make_vault(&tree, secret).await;
    let first = shared
        .folder_changes(&scope, &mut page)
        .await
        .expect("read");
    let second = shared
        .folder_changes(&scope, &mut page)
        .await
        .expect("read");

    // Assert
    assert_eq!(told(&first), (vec![], vec![secret]));
    assert_eq!(second, FolderChanges::default());
    drop(shared);
    tree.finish().await;
}

#[tokio::test]
async fn many_changes_are_told_in_parts_and_a_commit_of_several_files_stays_whole() {
    // Arrange
    let world = World::new().await;
    let shared = over(&world.tree).with_change_batch(2);
    let mut page = watch(&world, world.top).await;
    let files = world.tree.blobs(3).await.into_iter().enumerate();
    let files = files.map(|(at, blob)| new_file(world.top, &format!("{at}.txt"), blob));
    world
        .tree
        .service
        .publish(
            actor(world.tree.account),
            files.collect(),
            Vec::new(),
            sc_testdb::START,
        )
        .await
        .expect("three files at one number");
    update(&world, world.a, Some("renamed.txt"), None).await;

    // Act
    let mut parts = Vec::new();
    for _ in 0..3 {
        let part = shared.folder_changes(&world.scope, &mut page).await;
        let part = part.expect("read the changes");
        let mut names: Vec<String> = part.here.into_iter().map(|item| item.name).collect();
        names.sort_unstable();
        parts.push((names.join(" "), part.more));
    }

    // Assert
    let expected = [
        ("0.txt 1.txt 2.txt", true),
        ("renamed.txt", false),
        ("", false),
    ];
    assert_eq!(
        parts,
        expected.map(|(names, more)| (names.to_owned(), more))
    );
    drop(shared);
    world.finish().await;
}

#[tokio::test]
async fn a_folder_outside_the_share_is_not_followed_and_one_that_leaves_it_tells_nothing_more() {
    // Arrange
    let world = World::new().await;
    let mut never = world.outside();
    never.push(("a file", world.a));
    let mut inner = watch(&world, world.sub).await;
    let mut top = watch(&world, world.top).await;

    // Act
    let mut opened = Vec::new();
    for (what, folder) in never {
        opened.push((what, world.shared.watch_folder(&world.scope, folder).await));
    }
    add(&world, world.sub, "before.txt").await;
    update(&world, world.sub, None, Some(world.private)).await;
    add(&world, world.sub, "after.txt").await;
    let moved = world.shared.folder_changes(&world.scope, &mut inner).await;
    add(&world, world.top, "late.txt").await;
    delete(&world, world.outer).await;
    let deleted_above = world.shared.folder_changes(&world.scope, &mut top).await;

    // Assert
    for (what, answer) in opened {
        assert!(
            matches!(answer, Err(FolderWatchError::NotFound)),
            "{what}: {answer:?}"
        );
    }
    assert!(
        matches!(moved, Err(FolderWatchError::NotFound)),
        "{moved:?}"
    );
    assert!(
        matches!(deleted_above, Err(FolderWatchError::NotFound)),
        "{deleted_above:?}"
    );
    world.finish().await;
}

#[tokio::test]
async fn a_folder_with_more_items_than_the_limit_is_not_followed() {
    // Arrange: the folder has two items.
    let world = World::new().await;
    let shared = over(&world.tree).with_watch_limit(2);

    // Act
    let mut page = shared
        .watch_folder(&world.scope, world.top)
        .await
        .expect("two items fit");
    add(&world, world.top, "third.txt").await;
    let grown = shared.folder_changes(&world.scope, &mut page).await;
    let opened = shared.watch_folder(&world.scope, world.top).await;

    // Assert
    assert!(
        matches!(grown, Err(FolderWatchError::TooLarge)),
        "{grown:?}"
    );
    assert!(
        matches!(opened, Err(FolderWatchError::TooLarge)),
        "{opened:?}"
    );
    drop(shared);
    world.finish().await;
}
