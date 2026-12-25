//! What the tests of an item another user shares with the caller have in common: its routes, what 02 answers, and an
//! open share.

use contracts::{
    Disposition, Download, DownloadError, ListingPage, LiveFile, NodeKind, NodeState, NodeView,
    RevisionView, ShareRole, SharedScope, ThumbState, TreeReaderError, UserShareError,
};
use sc_clock::Timestamp;
use sc_ids::FileHash;
use uuid::Uuid;

use super::support::*;
use crate::auth::support::MEMBER_ACCOUNT;

pub const OPEN_SHARE: &str = "UserShareService::open";
pub const NODE_IN_SHARE: &str = "SharedTree::get_node";
pub const CHILDREN: &str = "SharedTree::list_children";
pub const FOLDERS: &str = "SharedTree::list_folders";
pub const REVISION_IN_SHARE: &str = "SharedTree::get_revision";
pub const FILE: &str = "SharedTree::resolve_live_file";
pub const CREATE_FOLDER: &str = "SharedTree::create_folder";
pub const UPDATE: &str = "SharedTree::update_node";
pub const DELETE_NODE: &str = "SharedTree::delete_node";

pub const SHARE: Uuid = Uuid::from_u128(0xF8);
pub const WHEN: Timestamp = Timestamp::from_unix_micros(1_793_956_272_123_456);

pub fn path(tail: &str) -> String {
    format!("/api/v1/received-shares/{SHARE}{tail}")
}

pub fn new_folder() -> String {
    format!(r#"{{"parent_id":"{NODE}","name":"Photos"}}"#)
}

/// Every route that reads, with the port method that decides whether the share reaches the item.
pub fn reads() -> [(&'static str, String, &'static str); 11] {
    let node = format!("/nodes/{NODE}");
    let revision = format!("/revisions/{REVISION}");
    [
        ("GET", path(&node), NODE_IN_SHARE),
        ("GET", path(&format!("{node}/children")), CHILDREN),
        ("GET", path(&revision), REVISION_IN_SHARE),
        ("GET", path(&format!("{node}/content")), FILE),
        ("HEAD", path(&format!("{node}/content")), FILE),
        (
            "GET",
            path(&format!("{revision}/content")),
            REVISION_IN_SHARE,
        ),
        (
            "HEAD",
            path(&format!("{revision}/content")),
            REVISION_IN_SHARE,
        ),
        ("GET", path(&format!("{node}/thumbnail")), FILE),
        ("HEAD", path(&format!("{node}/thumbnail")), FILE),
        ("GET", path(&format!("{node}/transcode")), FILE),
        ("HEAD", path(&format!("{node}/transcode")), FILE),
    ]
}

/// Every route that changes the shared folder, with its body and its port method.
pub fn changes() -> [(&'static str, String, String, &'static str); 3] {
    let node = path(&format!("/nodes/{NODE}"));
    let name = r#"{"name":"Photos"}"#.to_owned();
    [
        ("POST", path("/nodes"), new_folder(), CREATE_FOLDER),
        ("PATCH", node.clone(), name, UPDATE),
        ("DELETE", node, String::new(), DELETE_NODE),
    ]
}

pub fn node() -> NodeView {
    NodeView {
        id: NODE,
        parent_id: None,
        kind: NodeKind::Folder,
        name: "Trip".to_owned(),
        state: NodeState::Live,
        current_revision_id: None,
        size: None,
        content_hash: None,
        media_type: None,
        client_mtime: None,
        created_at: WHEN,
        updated_at: WHEN,
        seq: 7,
        thumb_state: ThumbState::None,
        vault: false,
    }
}

pub fn page() -> ListingPage {
    ListingPage {
        items: vec![node()],
        next: Some("trip".to_owned()),
    }
}

pub fn revision() -> RevisionView {
    RevisionView {
        id: REVISION,
        node_id: NODE,
        blob_id: BLOB_ID,
        size: 4,
        content_hash: FileHash::from_bytes([0xAB; 32]),
        blocklist: None,
        media_type: Some("text/html".to_owned()),
        client_mtime: None,
        client_meta: None,
        created_at: WHEN,
    }
}

pub fn file() -> LiveFile {
    LiveFile {
        kind: NodeKind::File,
        revision: Some(revision()),
        blob_ref: Some(BLOB_ID),
        vault: false,
    }
}

pub fn web_page() -> Result<Download, DownloadError> {
    served(Download {
        disposition: Disposition::Attachment,
        suggested_name: "page.html".to_owned(),
        ..full("text/html", 4)
    })
}

pub fn read<T>(value: T) -> Result<T, TreeReaderError> {
    Ok(value)
}

pub fn open_share(stack: &Stack) {
    let scope = SharedScope::from_share(
        SHARE,
        SHARE_ACCOUNT,
        MEMBER_ACCOUNT,
        NODE,
        ShareRole::Viewer,
    );
    stack
        .script
        .push(OPEN_SHARE, Ok::<_, UserShareError>(scope));
}

pub fn opened() -> String {
    format!("{OPEN_SHARE} ({MEMBER_ACCOUNT}, {SHARE})")
}

/// The start of every call to 02: the owner's tree, for this member.
pub fn in_share(key: &str, arguments: &str) -> String {
    format!("{key} {SHARE_ACCOUNT} {MEMBER_ACCOUNT} {arguments}")
}
