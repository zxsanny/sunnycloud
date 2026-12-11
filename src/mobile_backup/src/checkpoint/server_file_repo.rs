//! SQL of a reinstall and of edited photos (AC-46): the files the server held when this install began (`server_file`),
//! the link of an asset to one of them, and the name of an edit.

use rusqlite::{OptionalExtension, params};
use sync_core_proto::{FileHash, ListingItem, NodeKind};
use uuid::Uuid;

use super::account_repo::SERVER_LISTED_KEY;
use super::asset_repo::{AssetStore, NAME_TAKEN};
use super::upload_name::edited;
use super::{DbError, id_of};

/// A file of the camera folder, as the listing named it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerFile {
    pub node_id: Uuid,
    pub revision_id: Option<Uuid>,
    pub name: String,
}

impl AssetStore {
    pub fn server_is_listed(&self) -> Result<bool, DbError> {
        Ok(self.cursor_text(SERVER_LISTED_KEY)?.is_some())
    }

    /// A listing starts anew: the pages of one that was cut off may be stale.
    pub fn begin_server_listing(&self) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute("DELETE FROM server_file", [])?;
            Ok(())
        })
    }

    pub fn store_server_page(&self, items: &[ListingItem]) -> Result<(), DbError> {
        self.db.write(|transaction| {
            let mut insert = transaction.prepare(
                "INSERT OR REPLACE INTO server_file (node_id, revision_id, name, content_hash) \
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for item in items.iter().filter(|item| item.kind == NodeKind::File) {
                insert.execute(params![
                    item.node_id.as_bytes(),
                    item.current_revision.as_ref().map(Uuid::as_bytes),
                    item.name,
                    item.content_hash.as_ref().map(FileHash::as_bytes),
                ])?;
            }
            Ok(())
        })
    }

    /// Files of assets this checkpoint already knows are no news: they stay linked to those assets only.
    pub fn finish_server_listing(&self) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "DELETE FROM server_file WHERE node_id IN (SELECT node_id FROM asset)",
                [],
            )?;
            transaction.execute(
                "INSERT OR REPLACE INTO cursor (key, value) VALUES (?1, '1')",
                [SERVER_LISTED_KEY],
            )?;
            Ok(())
        })
    }

    /// A file with this content that no asset is linked to: the one named `name` first, then the shortest name, which
    /// is the one without a suffix.
    pub fn server_file(&self, hash: &FileHash, name: &str) -> Result<Option<ServerFile>, DbError> {
        self.db.read(|connection| {
            let row = connection
                .query_row(
                    "SELECT node_id, revision_id, name FROM server_file WHERE content_hash = ?1 \
                     ORDER BY name = ?2 DESC, length(name), name LIMIT 1",
                    params![hash.as_bytes(), name],
                    |row| {
                        Ok((
                            row.get::<_, Vec<u8>>(0)?,
                            row.get::<_, Option<Vec<u8>>>(1)?,
                            row.get(2)?,
                        ))
                    },
                )
                .optional()?;
            row.map(|(node_id, revision_id, name)| {
                Ok(ServerFile {
                    node_id: id_of(&node_id, "node id")?,
                    revision_id: revision_id
                        .map(|id| id_of(&id, "revision id"))
                        .transpose()?,
                    name,
                })
            })
            .transpose()
        })
    }

    /// The file is gone or has other content now.
    pub fn forget_server_file(&self, node_id: Uuid) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "UPDATE server_file SET content_hash = NULL WHERE node_id = ?1",
                [node_id.as_bytes()],
            )?;
            Ok(())
        })
    }

    /// The asset is `uploaded` as this file, under its name, and no other asset can be linked to it. The revision of an
    /// earlier upload stays as its original.
    pub fn link(
        &self,
        asset_id: i64,
        hash: &FileHash,
        client_key: Uuid,
        file: &ServerFile,
    ) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "UPDATE asset SET state = 'uploaded', content_hash = ?2, client_key = ?3, upload_name = ?4, \
                 original_id = coalesce(original_id, revision_id), node_id = ?5, revision_id = ?6 \
                 WHERE asset_id = ?1",
                params![
                    asset_id,
                    hash.as_bytes(),
                    client_key.as_bytes(),
                    file.name,
                    file.node_id.as_bytes(),
                    file.revision_id.as_ref().map(Uuid::as_bytes),
                ],
            )?;
            transaction.execute(
                "DELETE FROM server_file WHERE node_id = ?1",
                [file.node_id.as_bytes()],
            )?;
            Ok(())
        })
    }

    /// The name of an edit of the asset whose uploaded file is named `name`: that file keeps its own.
    pub fn edited_name(&self, asset_id: i64, name: &str) -> Result<String, DbError> {
        self.db.read(|connection| {
            let mut taken = connection.prepare(NAME_TAKEN)?;
            for candidate in edited(name) {
                if !taken.exists(params![candidate, asset_id])? {
                    return Ok(candidate);
                }
            }
            Err(DbError::Malformed("edit number"))
        })
    }
}
