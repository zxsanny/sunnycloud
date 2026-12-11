//! `add_pair`: checks the folder here, finds or makes the one on the server, and starts the pair.

use std::path::Path;
use std::sync::Arc;

use ipc_schema::{ControlError, ControlResult, PairSpec, PairTarget};
use sc_names::{NameKey, ValidName, name_key, split_path, validate_name};
use sync_core::SyncError;
use sync_core_proto::NodeKind;
use uuid::Uuid;

use super::answer::{blocking, in_time, internal, sync_error};
use super::{Connect, Control, Server};
use crate::change_applier::list_folder;
use crate::delete_guard::{create_sentinel, read_sentinel};
use crate::local_changes::Rules;
use crate::local_index::{LocalIndexStore, NewPair, Pair};
use crate::pair_worker::PairServer;
use crate::platform_fs::{FsError, PlatformFs};

impl<F: PlatformFs + 'static, C: Connect> Control<F, C> {
    /// To be called by one at a time.
    pub(super) async fn new_pair(&self, spec: PairSpec) -> ControlResult<i64> {
        let (fs, index) = (Arc::clone(&self.setup.fs), Arc::clone(&self.setup.index));
        let (root, rules) = (spec.local_root.clone(), spec.rules_text.clone());
        let case_insensitive =
            blocking(move || check_root(fs.as_ref(), &index, &root, &rules)).await?;

        let clock = self.setup.clock.as_ref();
        let (server, folder) = in_time(clock, async {
            let server = self.server().await?;
            let folder = find_folder(server.as_ref(), &spec.target).await;
            let folder = folder.map_err(|error| sync_error(&self.setup.session, &error))?;
            Ok((server, folder.ok_or(ControlError::UnknownFolder)?))
        })
        .await?;

        let (fs, index) = (Arc::clone(&self.setup.fs), Arc::clone(&self.setup.index));
        let pair = blocking(move || {
            let pairs = index.pairs().map_err(|error| internal(&error))?;
            if pairs.iter().any(|pair| pair.server_node_id == folder) {
                return Err(ControlError::AlreadyPaired);
            }
            let root = fs.open_root(Path::new(&spec.local_root));
            let root = root.map_err(|error| root_invalid(&error))?;
            let sentinel = create_sentinel(fs.as_ref(), &root).map_err(|error| {
                tracing::warn!(%error, "the folder cannot be marked as the root of a pair");
                ControlError::RootInvalid
            })?;
            let new = NewPair {
                server_node_id: folder,
                local_root: spec.local_root,
                rules: spec.rules_text,
                root_sentinel: sentinel,
                case_insensitive,
            };
            let id = index.add_pair(&new).map_err(|error| internal(&error))?;
            let pair = index.get_pair(id).map_err(|error| internal(&error))?;
            pair.ok_or(ControlError::UnknownPair)
        })
        .await?;
        // After a sign-out meanwhile it starts with the next sign-in, as every pair.
        if self.require_sign_in().is_ok() {
            let started = self.setup.pairs.start(&pair, server);
            started.map_err(|error| internal(&error))?;
        }
        Ok(pair.id)
    }
}

/// Whether names that differ only in case are one file there.
fn check_root<F: PlatformFs>(
    fs: &F,
    index: &LocalIndexStore,
    local_root: &str,
    rules: &str,
) -> ControlResult<bool> {
    let path = Path::new(local_root);
    if !path.is_absolute() {
        return Err(ControlError::RootInvalid);
    }
    match fs.is_cloud_managed(path) {
        Ok(false) => {}
        Ok(true) => return Err(ControlError::CloudManagedRoot),
        Err(error) => return Err(root_invalid(&error)),
    }
    let root = fs.open_root(path).map_err(|error| root_invalid(&error))?;
    let pairs = index.pairs().map_err(|error| internal(&error))?;
    if is_nested(fs, path, &root, &pairs).map_err(|error| root_invalid(&error))? {
        return Err(ControlError::RootNested);
    }
    // It makes a file, so it also tells whether the folder can be written to.
    let case_insensitive = fs.is_case_insensitive(&root);
    let case_insensitive = case_insensitive.map_err(|error| root_invalid(&error))?;
    Rules::parse(rules, case_insensitive)
        .map_err(|error| ControlError::RulesInvalid { line: error.line })?;
    Ok(case_insensitive)
}

/// Whether the folder is the root of a pair, inside of one, or around one. A root that is away now is compared by
/// the path the user gave it.
fn is_nested<F: PlatformFs>(
    fs: &F,
    path: &Path,
    root: &F::Dir,
    pairs: &[Pair],
) -> Result<bool, FsError> {
    let real = fs.real_path(path)?;
    for pair in pairs {
        let other = Path::new(&pair.local_root);
        let other = fs.real_path(other).unwrap_or_else(|_| other.to_owned());
        if real.starts_with(&other) || other.starts_with(&real) {
            return Ok(true);
        }
    }
    // The root of a pair under another path, such as a second mount of the same disk.
    let marked = read_sentinel(fs, root)?;
    Ok(marked.is_some_and(|id| {
        pairs
            .iter()
            .any(|pair| pair.root_sentinel.as_bytes() == id.as_slice())
    }))
}

fn root_invalid(error: &FsError) -> ControlError {
    tracing::warn!(%error, "the folder cannot be the root of a pair");
    ControlError::RootInvalid
}

/// `None` when there is no such folder.
async fn find_folder<S: Server>(
    server: &S,
    target: &PairTarget,
) -> Result<Option<Uuid>, SyncError> {
    let (path, create) = match target {
        PairTarget::NodeId { node_id } => {
            let Ok(folder) = Uuid::parse_str(node_id.as_str()) else {
                return Ok(None);
            };
            // Fails for a file, and for a node that is not there.
            server.list_children(folder, None).await?;
            return Ok(Some(folder));
        }
        PairTarget::Path {
            server_path,
            create_if_missing,
        } => (server_path.trim_matches('/'), *create_if_missing),
    };
    let names = match path {
        "" => Vec::new(),
        path => split_path(path).map_err(|_| SyncError::InvalidName)?,
    };
    let mut folder = server.root_node().await?.node_id;
    let mut names = names.into_iter();
    while let Some(name) = names.next() {
        match child(server, folder, &name).await? {
            Some((id, NodeKind::Folder)) => folder = id,
            Some(_) => return Ok(None),
            None if create => {
                folder = server.create_folder(folder, name.as_str()).await?.node_id;
                // What was just made is empty.
                for name in names.by_ref() {
                    folder = server.create_folder(folder, name.as_str()).await?.node_id;
                }
            }
            None => return Ok(None),
        }
    }
    Ok(Some(folder))
}

async fn child<S: PairServer>(
    server: &S,
    folder: Uuid,
    name: &ValidName,
) -> Result<Option<(Uuid, NodeKind)>, SyncError> {
    let wanted = name_key(name);
    let key = |name: &str| -> Option<NameKey> { Some(name_key(&validate_name(name).ok()?)) };
    let mut children = list_folder(server, folder).await?.into_iter();
    let found = children.find(|item| key(&item.name).as_ref() == Some(&wanted));
    Ok(found.map(|item| (item.node_id, item.kind)))
}
