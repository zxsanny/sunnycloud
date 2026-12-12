use std::sync::Arc;

use sync_core_proto::{FileHash, ListingItem, NodeKind};
use tempfile::TempDir;
use uuid::Uuid;

use super::db_in;
use crate::checkpoint::AssetStore;
use crate::source::{AssetDescriptor, ChangeToken};

#[test]
fn a_new_device_label_has_its_folder_listed_anew_without_the_files_of_known_photos() {
    // Arrange: one photo is linked to a file of the old folder.
    let dir = TempDir::new().expect("temp dir");
    let db = Arc::new(db_in(&dir));
    let assets = AssetStore::new(Arc::clone(&db));
    let (root, device) = (Uuid::from_u128(1), Uuid::from_u128(2));
    let bind = |label: &str| db.bind_account(root, label, device).expect("bind");
    let hash = FileHash::from([7; 32]);
    let items = [3, 4].map(|id| ListingItem {
        node_id: Uuid::from_u128(id),
        parent_id: None,
        kind: NodeKind::File,
        name: format!("{id}.jpg"),
        current_revision: None,
        content_hash: Some(hash),
    });
    let list = || {
        assets.begin_server_listing().expect("begin");
        assets.store_server_page(&items).expect("page");
        assets.finish_server_listing().expect("finish");
    };
    let photo = AssetDescriptor {
        asset_id: 9,
        change_token: ChangeToken(vec![1]),
        display_name: "3.jpg".to_owned(),
        mime: "image/jpeg".to_owned(),
        size: 1,
        date_taken: 0,
        group_id: None,
        content_identifier: None,
        relative_path: String::new(),
    };
    bind("Pixel 9");
    list();
    assets.store_listed(&[photo]).expect("the photo");
    let linked = assets
        .server_file(&hash, "3.jpg")
        .expect("read")
        .expect("a file");
    assets.link(9, &hash, device, &linked).expect("link");

    // Act
    bind("Pixel 9");
    let same = assets.server_is_listed().expect("read");
    bind("My phone");
    let other = assets.server_is_listed().expect("read");
    list();
    let left = assets
        .server_file(&hash, "3.jpg")
        .expect("read")
        .expect("a file");
    db.bind_account(Uuid::from_u128(5), "My phone", device)
        .expect("bind another account");
    let of_another_account = assets.server_file(&hash, "3.jpg").expect("read");

    // Assert
    assert_eq!((same, other), (true, false));
    assert_eq!(
        (linked.node_id, left.node_id),
        (items[0].node_id, items[1].node_id)
    );
    assert_eq!(of_another_account, None);
}
