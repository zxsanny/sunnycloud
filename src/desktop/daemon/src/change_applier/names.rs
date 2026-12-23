//! Which name a file or folder of the server has on this disk. One the disk cannot hold is saved as `%XX`; the entry
//! remembers the name on the server, and that is the one the pair worker sends.

use std::collections::HashSet;

use sc_names::{
    NameKey, escape_name, is_long_sealed_name, name_key, portable_check, validate_name,
};
use sync_core_proto::ChangeItem;
use uuid::Uuid;

use super::pass::{Pass, Why, join, matches};
use super::place::Placed;
use crate::local_index::{Entry, EntryState};
use crate::pair_worker::{PairServer, Seen, Stop, split};
use crate::platform_fs::PlatformFs;

pub(super) enum LocalName {
    Is(String),
    /// The folder cannot be listed now.
    Waits,
    /// No honest server sends such a name.
    Never,
}

/// Who has a name.
pub(super) enum Name {
    Free,
    Waits,
    Taken(Uuid),
}

impl<F: PlatformFs + 'static, S: PairServer> Pass<F, S> {
    /// Whether `node` can have the name `target`. An escaped name there makes room for it.
    pub(super) fn name(&self, target: &str, node: Uuid) -> Result<Name, Stop> {
        let on_disk = self.look(target);
        Ok(match (self.entry(target)?, on_disk) {
            (None, Seen::Gone) => Name::Free,
            // Another spelling of its own name on a case-insensitive disk.
            (Some(entry), Seen::There(_)) if entry.node_id == Some(node) => Name::Free,
            (Some(entry), Seen::There(stat))
                if entry.state == EntryState::Synced && matches(&entry, &stat) =>
            {
                let has_row =
                    |id: &Uuid| self.open.contains_key(id) || self.tombstones.contains_key(id);
                match entry.node_id.filter(has_row) {
                    Some(other) => Name::Taken(other),
                    None if self.gives_way(&entry)? => Name::Free,
                    None => Name::Waits,
                }
            }
            _ => Name::Waits,
        })
    }

    /// The name a file or folder gets in `folder`. One this disk cannot hold gets its escaped form, which nothing
    /// else there has. `own` are the entries of the node itself.
    pub(super) fn local_name(
        &self,
        folder: &str,
        name: &str,
        own: &[Entry],
    ) -> Result<LocalName, Stop> {
        // An entry of a vault (`Rules::excludes`): no disk has room for its name.
        if is_long_sealed_name(name) {
            return Ok(LocalName::Never);
        }
        let Ok(valid) = validate_name(name) else {
            tracing::error!("the server sent a name that is not allowed; it is left out");
            return Ok(LocalName::Never);
        };
        let fs = &self.setup.fs;
        let profile = fs.name_profile();
        if portable_check(&valid, profile).is_ok() {
            return Ok(LocalName::Is(name.to_owned()));
        }
        let listing = fs.walk_folder(&self.root, folder);
        let on_disk = match listing {
            Ok(listing) => listing.entries.into_iter().map(|e| e.name),
            Err(error) => {
                self.refused("a name that needs escaping", &error);
                return Ok(LocalName::Waits);
            }
        };
        let is_own = |name: &str| own.iter().any(|e| e.rel_path == join(folder, name));
        let taken: HashSet<NameKey> = on_disk
            .filter(|name| !is_own(name))
            .filter_map(|name| Some(name_key(&validate_name(&name).ok()?)))
            .collect();
        let escaped = escape_name(&valid, profile, &taken);
        Ok(LocalName::Is(escaped.as_str().to_owned()))
    }

    /// The file or folder of `entry` has an escaped name that is the real name of another one. It takes the next
    /// free one.
    fn gives_way(&self, entry: &Entry) -> Result<bool, Stop> {
        let Some(name) = &entry.escaped_from else {
            return Ok(false);
        };
        let folder = split(&entry.rel_path).0;
        let LocalName::Is(next) = self.local_name(folder, name, &[])? else {
            return Ok(false);
        };
        Ok(self.move_to(entry, &join(folder, &next), name)?.is_none())
    }

    /// Moves the file or folder of `entry`, with everything below it, to `target`, its place for `name`. `Some`
    /// when it did not happen. The disk goes first: after a stop in between the pair worker finds the file by its
    /// id, at the place the server has.
    pub(super) fn move_to(
        &self,
        entry: &Entry,
        target: &str,
        name: &str,
    ) -> Result<Option<Placed>, Stop> {
        let from = &entry.rel_path;
        if target.starts_with(&format!("{from}/")) {
            // What it moves into has to leave it first.
            return Ok(Some(Placed::Later(Why::NoParent)));
        }
        let node = entry.node_id.unwrap_or_default();
        match self.name(target, node)? {
            Name::Free => {}
            Name::Waits => return Ok(Some(Placed::Waits)),
            Name::Taken(other) => return Ok(Some(Placed::Later(Why::Taken(other)))),
        }
        let _link = self.setup.link.lock();
        if !self.is_clean(entry) || !self.is_settled_below(entry)? {
            return Ok(Some(Placed::Waits));
        }
        if let Err(error) = self.setup.fs.rename_new(&self.root, from, target) {
            self.refused("a move", &error);
            return Ok(Some(Placed::Waits));
        }
        let moved = Entry {
            rel_path: target.to_owned(),
            escaped_from: escaped_from(target, name),
            ..entry.clone()
        };
        self.setup.index.move_entry(from, &moved)?;
        note_escaped(&moved);
        Ok(None)
    }

    /// The new name on the server looks the same here as the old one.
    pub(super) fn remember_name(&self, path: &str, item: &ChangeItem) -> Result<(), Stop> {
        let _link = self.setup.link.lock();
        if let Some(entry) = self.entry(path)?
            && entry.node_id == Some(item.node_id)
        {
            let renamed = Entry {
                escaped_from: escaped_from(path, &item.name),
                ..entry
            };
            self.setup.index.upsert_entries(&[renamed])?;
        }
        Ok(())
    }
}

/// What the entry at `path` remembers when that is not the name on the server.
pub(crate) fn escaped_from(path: &str, name: &str) -> Option<String> {
    (split(path).1 != name).then(|| name.to_owned())
}

pub(crate) fn note_escaped(entry: &Entry) {
    if entry.escaped_from.is_some() {
        tracing::warn!(node = ?entry.node_id, "name escaped");
        tracing::debug!(path = %entry.rel_path, "name escaped");
    }
}
