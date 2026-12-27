//! AZ-4711 (ADR-021): a share of a vault root. Its member reaches that vault's nodes, with the `client_meta` that opens
//! them, and nothing else; an editor changes them inside the vault. A share of a node inside a vault reaches nothing.

use contracts::{
    LiveFileLookup, NodeView, ShareRole, SharedTree, TreeReaderError, TreeServiceError,
};
use sunnycloud_testkit::sealed_name;

use crate::tree::shared_support::{World, make, make_vault, share};

fn names(items: &[NodeView]) -> Vec<&str> {
    items.iter().map(|item| item.name.as_str()).collect()
}

#[tokio::test]
async fn a_member_of_the_shared_vault_reads_its_files_with_their_keys_and_nothing_outside_it() {
    // Arrange
    let world = World::new().await;
    let (member, _) = world.tree.add_account().await;
    let scope = share(&world.tree, world.vault, member, ShareRole::Viewer).await;
    // Another vault of the same owner, which nobody shared (AZ-4754).
    let private = make(&world.tree, world.tree.root, "own vault").await;
    make_vault(&world.tree, private).await;
    let private_file = make(&world.tree, private, &sealed_name("mine")).await;
    let tree = &world.shared;

    // Act
    let root = tree
        .get_node(&scope, world.vault)
        .await
        .expect("the vault root");
    let page = tree
        .list_children(&scope, world.vault, None, 0)
        .await
        .expect("list the vault");
    let file = tree
        .resolve_live_file(&scope, world.vault_file)
        .await
        .expect("resolve the vault file");
    let revision = tree
        .get_revision(&scope, world.vault_revision)
        .await
        .expect("the vault file's revision");
    let mut outside = Vec::new();
    for node in [
        world.top,
        world.a,
        world.sub,
        world.tree.root,
        private,
        private_file,
    ] {
        outside.push(format!("{:?}", tree.get_node(&scope, node).await));
    }
    let tops = tree
        .live_tops(&[
            (world.tree.account, world.vault),
            (world.tree.account, world.vault_file),
        ])
        .await
        .expect("describe the tops");

    // Assert
    assert!(root.vault, "the root is shown as a vault");
    assert_eq!(names(&page.items), [sealed_name("key")]);
    let LiveFileLookup::Found(file) = file else {
        panic!("the vault file is in the share");
    };
    assert!(
        file.revision
            .and_then(|revision| revision.client_meta)
            .is_some(),
        "the wrapped file key reaches the member"
    );
    assert!(revision.client_meta.is_some());
    assert_eq!(
        outside,
        vec![format!("{:?}", Err::<NodeView, _>(TreeReaderError::NotFound)); 6]
    );
    assert_eq!(
        tops.iter().map(|top| top.id).collect::<Vec<_>>(),
        [world.vault],
        "Shared with me lists the vault root, never a node inside it"
    );
    world.finish().await;
}

#[tokio::test]
async fn an_editor_of_the_shared_vault_changes_it_inside_and_cannot_take_a_file_out() {
    // Arrange
    let world = World::new().await;
    let (member, _) = world.tree.add_account().await;
    let scope = share(&world.tree, world.vault, member, ShareRole::Editor).await;
    let inner = make(&world.tree, world.vault, &sealed_name("inner")).await;
    let tree = &world.shared;

    // Act
    let created = tree
        .create_folder(&scope, inner, &sealed_name("new"))
        .await
        .expect("create inside the vault");
    let renamed = tree
        .update_node(
            &scope,
            world.vault_file,
            Some(&sealed_name("renamed")),
            None,
        )
        .await
        .expect("rename inside the vault");
    let moved = tree
        .update_node(&scope, world.vault_file, None, Some(inner))
        .await
        .expect("move inside the vault");
    let taken_out = tree
        .update_node(&scope, world.vault_file, None, Some(world.top))
        .await;
    let root_moved = tree
        .update_node(&scope, world.vault, None, Some(world.top))
        .await;
    let deleted = tree.delete_node(&scope, created.id, None).await;

    // Assert
    assert!(created.vault, "a new folder joins the vault");
    assert_eq!(renamed.name, sealed_name("renamed"));
    assert_eq!(moved.parent_id, Some(inner));
    assert!(
        matches!(taken_out, Err(TreeServiceError::NotFound)),
        "{taken_out:?}"
    );
    assert!(
        matches!(root_moved, Err(TreeServiceError::Forbidden)),
        "{root_moved:?}"
    );
    deleted.expect("delete inside the vault");
    world.finish().await;
}

#[tokio::test]
async fn a_viewer_of_the_shared_vault_changes_nothing() {
    // Arrange
    let world = World::new().await;
    let (member, _) = world.tree.add_account().await;
    let scope = share(&world.tree, world.vault, member, ShareRole::Viewer).await;
    let before = world.rows().await;
    let tree = &world.shared;

    // Act
    let created = tree
        .create_folder(&scope, world.vault, &sealed_name("new"))
        .await;
    let renamed = tree
        .update_node(&scope, world.vault_file, Some(&sealed_name("x")), None)
        .await;
    let deleted = tree.delete_node(&scope, world.vault_file, None).await;

    // Assert
    for answer in [
        format!("{created:?}"),
        format!("{renamed:?}"),
        format!("{deleted:?}"),
    ] {
        assert!(answer.contains("Forbidden"), "{answer}");
    }
    assert_eq!(world.rows().await, before);
    world.finish().await;
}

#[tokio::test]
async fn a_share_of_a_node_inside_a_vault_reaches_nothing() {
    // Arrange
    let world = World::new().await;
    let (member, _) = world.tree.add_account().await;
    let inner = make(&world.tree, world.vault, &sealed_name("inner")).await;
    // 06 refuses this share; the row is written by hand, so the tree's own rule is what is tested.
    let scope = share(&world.tree, inner, member, ShareRole::Editor).await;
    let tree = &world.shared;

    // Act
    let top = tree.get_node(&scope, inner).await;
    let listed = tree.list_children(&scope, inner, None, 0).await;
    let created = tree.create_folder(&scope, inner, &sealed_name("new")).await;
    let tops = tree
        .live_tops(&[(world.tree.account, inner)])
        .await
        .expect("describe the tops");

    // Assert
    assert!(matches!(top, Err(TreeReaderError::NotFound)), "{top:?}");
    assert!(
        matches!(listed, Err(TreeReaderError::NotFound)),
        "{listed:?}"
    );
    assert!(created.is_err(), "{created:?}");
    assert!(tops.is_empty());
    world.finish().await;
}
