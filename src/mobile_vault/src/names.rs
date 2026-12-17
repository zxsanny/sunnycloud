//! The names of files and folders in the vault (owner decision D54). The server stores them sealed, so it can neither
//! check nor sort them, nor see that a folder has a name already: all of that happens here.

use sc_names::{name_key, validate_name};
use sync_core_proto::NodeKind;
use uuid::Uuid;
use vault_core::{EntryKind, OpenedName, Session, VaultError, open_name};

use crate::error::PhoneVaultError;
use crate::server::VaultItem;

/// One row of a vault folder.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
pub struct VaultEntry {
    pub node_id: Uuid,
    pub parent: Uuid,
    pub kind: NodeKind,
    /// `None` when nobody with the vault's key gave this name: the entry was changed or damaged on the server.
    pub name: Option<String>,
    /// The name without the suffix that the server gives a conflict copy: what a rename starts from.
    pub plain_name: Option<String>,
    /// The name as the server lists it; the calls on this entry need it.
    pub listed: String,
    pub revision: Option<Uuid>,
    /// Of the encrypted content, which is 16 bytes longer for each MiB.
    pub size: Option<u64>,
    /// When it last changed, as the server's RFC 3339 text.
    pub updated_at: Option<String>,
}

pub(crate) fn kind_of(kind: NodeKind) -> EntryKind {
    match kind {
        NodeKind::File => EntryKind::File,
        NodeKind::Folder => EntryKind::Folder,
    }
}

/// The rules of every name on the server, which cannot apply them to a sealed one.
pub(crate) fn allowed(name: &str) -> Result<(), PhoneVaultError> {
    match validate_name(name) {
        Ok(_) => Ok(()),
        Err(sc_names::NameError::TooLong(_)) => Err(PhoneVaultError::NameTooLong {
            limit: vault_core::constants::ENTRY_NAME_MAX_BYTES as u64,
        }),
        Err(_) => Err(PhoneVaultError::NameNotAllowed),
    }
}

/// The folder as a person sees it: by name, what cannot be read last.
pub(crate) fn entries(
    session: &Session,
    folder: Uuid,
    items: Vec<VaultItem>,
) -> Result<Vec<VaultEntry>, PhoneVaultError> {
    let mut entries = Vec::with_capacity(items.len());
    for item in items {
        entries.push(entry(session, folder, item)?);
    }
    entries.sort_by_cached_key(|entry| {
        let key = entry.name.as_deref().map(key_of);
        (key.is_none(), key, entry.node_id)
    });
    Ok(entries)
}

fn entry(session: &Session, parent: Uuid, item: VaultItem) -> Result<VaultEntry, PhoneVaultError> {
    let opened = session.with(|vault| open_name(vault, &item.name, kind_of(item.kind)));
    let opened = match opened {
        Ok(opened) => Some(opened),
        Err(VaultError::Closed) => return Err(PhoneVaultError::Locked),
        // Whatever is wrong with one name, the others are still listed.
        Err(_) => None,
    };
    Ok(VaultEntry {
        node_id: item.node_id,
        parent,
        kind: item.kind,
        name: opened.as_ref().map(|opened| shown(opened, item.kind)),
        plain_name: opened.map(|opened| opened.name.to_string()),
        listed: item.name,
        revision: item.current_revision,
        size: item.size,
        updated_at: item.updated_at,
    })
}

/// The server puts the suffix of a conflict copy after the sealed name; a person expects it before the extension.
fn shown(opened: &OpenedName, kind: NodeKind) -> String {
    let (name, suffix) = (opened.name.as_str(), opened.server_suffix.as_str());
    match name.rfind('.') {
        Some(dot) if dot > 0 && kind == NodeKind::File => {
            format!("{}{suffix}{}", &name[..dot], &name[dot..])
        }
        _ => format!("{name}{suffix}"),
    }
}

/// Two names with one key are the same name for a person. A shown name with a suffix can be longer than a valid one.
fn key_of(name: &str) -> String {
    validate_name(name).map_or_else(
        |_| name.to_lowercase(),
        |name| name_key(&name).as_str().to_owned(),
    )
}

/// Whether the folder lists `name` already, also in another case, for an entry other than `except`.
pub(crate) fn is_taken(entries: &[VaultEntry], name: &str, except: Option<Uuid>) -> bool {
    let key = key_of(name);
    entries.iter().any(|entry| {
        Some(entry.node_id) != except
            && entry
                .name
                .as_deref()
                .is_some_and(|name| key_of(name) == key)
    })
}
