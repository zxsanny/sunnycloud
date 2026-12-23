//! What the fake server tells the other devices: the change feed and the content of files.

use std::collections::BTreeMap;

use sc_clock::parse_rfc3339;
use sync_core::{DownloadSink, SyncError, Verified};
use sync_core_proto::{ChangeItem, ChangeState, NodeKind, RevisionRef};
use uuid::Uuid;

use super::server::{FakeServer, Node, hash_of};

/// What one device knows: the nodes as they were when it last read the feed.
pub type SeenNodes = BTreeMap<Uuid, Node>;

impl FakeServer {
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<_> = self
            .state()
            .nodes
            .values()
            .map(|n| n.name.clone())
            .collect();
        names.sort();
        names
    }

    pub fn add_folder(&self, parent: Uuid, name: &str) -> Uuid {
        self.state().add(parent, name, None)
    }

    pub fn add_file(&self, parent: Uuid, name: &str, data: &[u8]) -> (Uuid, Uuid) {
        let mut state = self.state();
        let revision = state.new_revision();
        let file = Some((revision, state.keep(data)));
        (state.add(parent, name, file), revision)
    }

    /// Another device changes the file.
    pub fn edit(&self, node: Uuid, data: &[u8]) {
        let mut state = self.state();
        let file = Some((state.new_revision(), state.keep(data)));
        state.nodes.get_mut(&node).expect("node").file = file;
    }

    /// The latest state of every node that changed since `seen`. As on the real server, the tombstone of a folder
    /// stands for everything below it.
    pub fn changes(&self, seen: &mut SeenNodes) -> Vec<ChangeItem> {
        let mut state = self.state();
        let now = state.nodes.clone();
        let mut items = Vec::new();
        for (id, node) in &now {
            if seen.get(id) != Some(node) {
                state.seq += 1;
                items.push(item(*id, node, ChangeState::Live, state.seq));
            }
        }
        for (id, node) in seen.iter().filter(|(id, _)| !now.contains_key(id)) {
            let with_its_folder =
                seen.contains_key(&node.parent) && !now.contains_key(&node.parent);
            if !with_its_folder {
                state.seq += 1;
                items.push(item(*id, node, ChangeState::Tombstone, state.seq));
            }
        }
        *seen = now;
        items
    }

    /// The `client_mtime` of every committed file.
    pub fn file_times(&self) -> Vec<(String, Option<String>)> {
        self.state().file_times.clone()
    }

    /// What is in the files below `folder`, by path.
    pub fn files_below(&self, folder: Uuid) -> BTreeMap<String, Vec<u8>> {
        let state = self.state();
        let mut files = BTreeMap::new();
        let mut open = vec![(folder, String::new())];
        while let Some((parent, path)) = open.pop() {
            for (id, node) in state.nodes.iter().filter(|(_, n)| n.parent == parent) {
                let path = crate::change_applier::join(&path, &node.name);
                match node.file {
                    Some((_, hash)) => {
                        files.insert(path, state.contents[&hash].clone());
                    }
                    None => open.push((*id, path)),
                }
            }
        }
        files
    }

    /// Another device deletes the file or folder, with everything below it.
    pub fn remove(&self, node: Uuid) {
        let mut state = self.state();
        let mut gone = vec![node];
        while let Some(id) = gone.pop() {
            state.nodes.remove(&id);
            let below = state.nodes.iter().filter(|(_, n)| n.parent == id);
            gone.extend(below.map(|(id, _)| *id));
        }
    }

    pub fn put_back(&self, id: Uuid, node: Node) {
        self.state().nodes.insert(id, node);
    }

    /// Another device gives the node another name or folder.
    pub fn relocate(&self, node: Uuid, parent: Uuid, name: &str) {
        let mut state = self.state();
        let moved = state.nodes.get_mut(&node).expect("node");
        (moved.parent, moved.name) = (parent, name.to_owned());
    }

    /// Every download fails like this after the first bytes.
    /// The server has the file, but its content is gone.
    pub fn lose_content(&self, content: &[u8]) {
        let hash = hash_of(content).file_hash;
        self.state().contents.remove(&hash);
    }

    pub fn refuse_download(&self, error: Option<SyncError>) {
        self.state().refuse_download = error;
    }

    /// Runs once after the next download got its content and before it ends.
    pub fn during_download(&self, action: impl FnOnce() + Send + 'static) {
        self.state().during_download = Some(Box::new(action));
    }

    pub(super) fn send_content(
        &self,
        revision: &RevisionRef,
        sink: &dyn DownloadSink,
    ) -> Result<Verified, SyncError> {
        let mut state = self.call()?;
        state.calls.push("download".to_owned());
        let data = state.contents.get(&revision.content_hash).cloned();
        let data = data.ok_or(SyncError::NotFound)?;
        let half = data.len() / 2;
        let write = |offset: usize, part: &[u8]| {
            let written = sink.write_verified(offset as u64, part.to_vec().into());
            written.map_err(|error| SyncError::Io { kind: error.kind() })
        };
        write(0, &data[..half])?;
        if let Some(error) = state.refuse_download.clone() {
            sink.finish(false).expect("finish");
            return Err(error);
        }
        write(half, &data[half..])?;
        let time = state.times.get(&revision.revision_id).cloned();
        let action = state.during_download.take();
        drop(state);
        if let Some(action) = action {
            action();
        }
        sink.finish(true).expect("finish");
        Ok(Verified {
            file_hash: revision.content_hash,
            mtime_ns: time.map(|t| parse_rfc3339(&t).expect("time").as_unix_micros() * 1000),
        })
    }
}

fn item(id: Uuid, node: &Node, state: ChangeState, seq: u64) -> ChangeItem {
    ChangeItem {
        node_id: id,
        parent_id: Some(node.parent),
        kind: if node.file.is_some() {
            NodeKind::File
        } else {
            NodeKind::Folder
        },
        name: node.name.clone(),
        state,
        revision_id: node.file.map(|f| f.0),
        size: None,
        content_hash: node.file.map(|f| f.1),
        seq,
    }
}
