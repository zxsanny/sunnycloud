//! The server's folder listings, and the rows made from them and from entries.

use sync_core::SyncError;
use sync_core_proto::{ChangeItem, ChangeState, ListingItem, NodeKind};
use uuid::Uuid;

use crate::local_index::{Entry, KeptRow};
use crate::pair_worker::PairServer;

/// Folders the server is asked about together: a tree of many small folders would else cost a round trip each.
pub(crate) const LISTINGS_AT_ONCE: usize = 8;

/// Everything right below `folder`, all pages.
pub(crate) async fn list_folder<S: PairServer>(
    server: &S,
    folder: Uuid,
) -> Result<Vec<ListingItem>, SyncError> {
    let (mut items, mut after) = (Vec::new(), None);
    loop {
        let page = server.list_children(folder, after).await?;
        items.extend(page.items);
        after = page.next;
        if after.is_none() {
            return Ok(items);
        }
    }
}

pub(crate) fn live_row(item: ListingItem, parent: Uuid, seq: u64) -> ChangeItem {
    ChangeItem {
        node_id: item.node_id,
        parent_id: Some(parent),
        kind: item.kind,
        name: item.name,
        state: ChangeState::Live,
        revision_id: item.current_revision,
        size: None,
        content_hash: item.content_hash,
        seq,
    }
}

/// What the feed would say about a node the server does not list any more.
pub(crate) fn gone_row(entry: &Entry, node: Uuid, parent: Option<Uuid>, seq: u64) -> KeptRow {
    let is_folder = entry.content_hash.is_none();
    KeptRow {
        item: ChangeItem {
            node_id: node,
            parent_id: parent,
            kind: if is_folder {
                NodeKind::Folder
            } else {
                NodeKind::File
            },
            name: entry.server_name().to_owned(),
            state: ChangeState::Tombstone,
            revision_id: None,
            size: None,
            content_hash: None,
            seq,
        },
        relist: false,
    }
}
