use std::collections::{HashMap, HashSet, VecDeque};

use futures_util::future::try_join_all;
use sync_core_proto::{ListingItem, NodeKind};
use uuid::Uuid;

use crate::change_applier::{LISTINGS_AT_ONCE, join, list_folder};
use crate::local_changes::Rules;
use crate::pair_worker::{PairServer, Stop};

pub(super) struct Listed {
    pub parent: Uuid,
    pub item: ListingItem,
}

/// Everything the server has in the folder of the pair, except what the rules exclude. A folder comes before what is
/// in it.
pub(super) struct Tree {
    items: Vec<Listed>,
    by_node: HashMap<Uuid, usize>,
}

impl Tree {
    /// Fails as a whole, also when a folder goes away meanwhile: what is missing in a listing counts as deleted.
    pub(super) async fn list<S: PairServer>(
        server: &S,
        root: Uuid,
        rules: &Rules,
    ) -> Result<Self, Stop> {
        let mut tree = Self {
            items: Vec::new(),
            by_node: HashMap::new(),
        };
        let mut listed = HashSet::from([root]);
        let mut folders = VecDeque::from([(root, String::new())]);
        while !folders.is_empty() {
            let next: Vec<_> = folders
                .drain(..folders.len().min(LISTINGS_AT_ONCE))
                .collect();
            let contents =
                try_join_all(next.iter().map(|(folder, _)| list_folder(server, *folder))).await?;
            for ((parent, path), items) in next.into_iter().zip(contents) {
                for item in items {
                    let path = join(&path, &item.name);
                    let is_folder = item.kind == NodeKind::Folder;
                    // Moved by another device while this runs: the feed brings where it is now.
                    if rules.excludes(&path, is_folder) || !listed.insert(item.node_id) {
                        continue;
                    }
                    if is_folder {
                        folders.push_back((item.node_id, path));
                    }
                    tree.by_node.insert(item.node_id, tree.items.len());
                    tree.items.push(Listed { parent, item });
                }
            }
        }
        Ok(tree)
    }

    pub(super) fn get(&self, node: Uuid) -> Option<&ListingItem> {
        Some(&self.items[*self.by_node.get(&node)?].item)
    }

    pub(super) fn items(&self) -> &[Listed] {
        &self.items
    }

    pub(super) fn into_items(self) -> Vec<Listed> {
        self.items
    }
}
