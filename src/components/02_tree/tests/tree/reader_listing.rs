//! AZ-3707 AC-1 (complete ordered paging) and AC-2 (limits and listing errors), on DS-02 (IT-02-16).

use std::collections::HashSet;

use contracts::{ListingPage, NodeKind, TreeReader, TreeReaderError};
use sc_names::{name_key, validate_name};
use sunnycloud_tree::PgTreeReader;
use uuid::Uuid;

use crate::tree::mutation_support::Tree;
use crate::tree::reader_support::{DS02_FOLDER_EVERY, ds02, reader};

/// Every page from the start, following `next` with the default limit.
async fn all_pages(reader: &PgTreeReader, account: Uuid, folder: Uuid) -> Vec<ListingPage> {
    let mut pages: Vec<ListingPage> = Vec::new();
    loop {
        let after = pages.last().and_then(|page| page.next.clone());
        if !pages.is_empty() && after.is_none() {
            return pages;
        }
        let page = reader
            .list_children(account, folder, after.as_deref(), 0)
            .await
            .expect("page");
        pages.push(page);
    }
}

fn key_of(name: &str) -> String {
    name_key(&validate_name(name).expect("a listed name is valid"))
        .as_str()
        .to_owned()
}

/// `ds02_lists_in_ten_default_pages_of_unique_names_in_name_key_order` and
/// `ds02_clamps_the_limit_and_refuses_a_garbage_cursor_a_file_and_a_missing_id` on one DS-02 seed (10,000 rows, 3,000
/// every day).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ds02_lists_in_ten_default_pages_in_name_key_order_clamps_the_limit_and_refuses_bad_targets()
 {
    // Arrange
    let tree = Tree::new().await;
    let entries = sc_testdb::everyday_or_full(3_000, 10_000);
    let folder_count = entries / DS02_FOLDER_EVERY;
    let first_folders = folder_count * 3 / 5;
    let limit = u32::try_from(first_folders).expect("fits");
    let (folder, file) = ds02(&tree, entries).await;
    let paging = reader(&tree, 1000);
    let clamping = reader(&tree, 1500);
    let account = tree.account;

    // Act
    let pages = all_pages(&paging, account, folder).await;
    let clamped = clamping
        .list_children(account, folder, None, 5000)
        .await
        .expect("clamped page");
    let garbage = clamping
        .list_children(account, folder, Some("not/a key"), 0)
        .await;
    let a_file = clamping.list_children(account, file, None, 0).await;
    let missing = clamping
        .list_children(account, Uuid::new_v4(), None, 0)
        .await;
    let folders = TreeReader::list_folders(&paging, account, folder, None, 0)
        .await
        .expect("the folders");
    let some = TreeReader::list_folders(&paging, account, folder, None, limit)
        .await
        .expect("the first folders");
    let rest = TreeReader::list_folders(&paging, account, folder, some.next.as_deref(), limit)
        .await
        .expect("the other folders");

    // Assert
    let keys: Vec<String> = pages
        .iter()
        .flat_map(|page| page.items.iter().map(|item| key_of(&item.name)))
        .collect();
    let unique: HashSet<&String> = keys.iter().collect();
    assert_eq!(pages.len(), entries / 1000, "default pages");
    assert_eq!(keys.len(), entries, "every entry once");
    assert_eq!(unique.len(), entries, "unique names");
    assert!(
        keys.windows(2).all(|pair| pair[0] < pair[1]),
        "name_key order"
    );
    assert!(
        pages[..pages.len() - 1]
            .iter()
            .all(|page| page.items.len() == 1000
                && page.next.as_deref()
                    == page.items.last().map(|item| key_of(&item.name)).as_deref()),
        "full pages continue after their last key"
    );
    assert_eq!(
        pages.last().expect("a page").next,
        None,
        "the last page has no next"
    );
    assert_eq!(clamped.items.len(), 1500, "the limit is clamped");
    assert!(clamped.next.is_some(), "a clamped page continues");
    assert!(
        matches!(garbage, Err(TreeReaderError::InvalidCursor)),
        "a garbage cursor"
    );
    assert!(matches!(a_file, Err(TreeReaderError::NotAFolder)), "a file");
    assert!(
        matches!(missing, Err(TreeReaderError::NotFound)),
        "a missing id"
    );
    let ids = |page: &ListingPage| page.items.iter().map(|item| item.id).collect::<Vec<_>>();
    let listed: Vec<Uuid> = pages
        .iter()
        .flat_map(|page| &page.items)
        .filter(|item| item.kind == NodeKind::Folder)
        .map(|item| item.id)
        .collect();
    assert_eq!(listed.len(), folder_count, "the folders among the entries");
    assert_eq!(ids(&folders), listed, "every folder in the same order");
    assert_eq!(folders.next, None);
    assert_eq!([ids(&some), ids(&rest)].concat(), listed, "two pages");
    assert_eq!((some.items.len(), rest.next), (first_folders, None));
    drop(paging);
    drop(clamping);
    tree.finish().await;
}
