//! SQL of the backup loop over the `asset` and `cursor` tables (17 §4). Every method is one transaction.

use std::collections::HashSet;
use std::sync::Arc;

use rusqlite::{OptionalExtension, params};
use sync_core_proto::FileHash;
use uuid::Uuid;

use super::summary_repo::{STORAGE_TOTAL_KEY, STORAGE_USED_KEY};
use super::upload_name::with_asset_id;
use super::{CheckpointDb, DbError};
use crate::source::{AssetDescriptor, ChangeToken};

/// States of an asset that still has work: `hashing` is read as `new` (a hash that was never stored).
pub(super) const PENDING: &str = "state IN ('new', 'hashing', 'uploading')";
const PAUSED_KEY: &str = "paused";
const ERROR_MESSAGE_KEY: &str = "last_error";
const ERROR_ID_KEY: &str = "last_error_id";
/// The cursor key discovery and `status` share: the access level the last run saw.
pub const ACCESS_LEVEL_KEY: &str = "access_level";
/// The cursor key discovery and `status` share: how many assets the host showed at the start of the last run.
pub const VISIBLE_NOW_KEY: &str = "visible_count";
/// Another asset, or a file the server held before this install, has this name (ASCII case folded, the indexes
/// `asset_upload_name_lower` and `server_file_name_lower`).
pub(super) const NAME_TAKEN: &str = "SELECT 1 FROM asset WHERE lower(upload_name) = lower(?1) AND asset_id != ?2 \
     UNION ALL SELECT 1 FROM server_file WHERE lower(name) = lower(?1) LIMIT 1";
pub(super) const HASH_LEN: usize = 32;

/// This stored row has the content hash, the name and the ids of an upload that was acknowledged. Once such an asset is
/// listed again it has no `client_key`, while a hash of an upload not yet acknowledged always has one.
const ON_THE_SERVER: &str =
    "asset.state = 'uploaded' OR (asset.content_hash IS NOT NULL AND asset.client_key IS NULL)";

/// The commit acknowledgement of one asset. `NothingToSend` knows no node, a conflict copy no revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Acknowledged {
    pub client_key: Uuid,
    pub node_id: Option<Uuid>,
    pub revision_id: Option<Uuid>,
}

/// How an asset ended: the `skipped_*` and `failed` states. They hold until its change token moves; a `failed` one is
/// also tried again by [`AssetStore::retry_failed`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetEnd {
    Gone,
    Name,
    Size,
    Failed,
}

impl AssetEnd {
    fn state(self) -> &'static str {
        match self {
            Self::Gone => "skipped_gone",
            Self::Name => "skipped_name",
            Self::Size => "skipped_size",
            Self::Failed => "failed",
        }
    }
}

/// Assets per state. `visible` is every stored asset, counted apart from the states, so the sum rule of the
/// contract is checked against the rows and not assumed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AssetCounts {
    pub visible: u64,
    pub uploaded: u64,
    pub pending: u64,
    pub gone: u64,
    pub name: u64,
    pub size: u64,
    pub failed: u64,
}

/// The message and correlation id of the last error, as `status` shows them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredError {
    pub message: String,
    pub correlation_id: String,
}

#[derive(Clone, Debug)]
pub struct AssetStore {
    pub(super) db: Arc<CheckpointDb>,
}

fn id_bytes(id: Option<Uuid>) -> Option<Vec<u8>> {
    id.map(|id| id.as_bytes().to_vec())
}

/// The upload name is chosen when the row is stored and kept in it: a name another asset holds gets the asset id.
/// The result is only used for a row that is new or whose token changed.
fn chosen_name(
    taken: &mut rusqlite::Statement<'_>,
    descriptor: &AssetDescriptor,
) -> Result<String, DbError> {
    let held = taken.exists(params![descriptor.display_name, descriptor.asset_id])?;
    Ok(if held {
        with_asset_id(&descriptor.display_name, descriptor.asset_id)
    } else {
        descriptor.display_name.clone()
    })
}

fn size_of(descriptor: &AssetDescriptor) -> Result<i64, DbError> {
    i64::try_from(descriptor.size).map_err(|_| DbError::Malformed("asset size"))
}

impl AssetStore {
    pub fn new(db: Arc<CheckpointDb>) -> Self {
        Self { db }
    }

    pub fn cursor_text(&self, key: &str) -> Result<Option<String>, DbError> {
        self.db.read(|connection| {
            Ok(connection
                .query_row("SELECT value FROM cursor WHERE key = ?1", [key], |row| {
                    row.get(0)
                })
                .optional()?)
        })
    }

    pub fn set_cursor_text(&self, key: &str, value: &str) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "INSERT OR REPLACE INTO cursor (key, value) VALUES (?1, ?2)",
                params![key, value],
            )?;
            Ok(())
        })
    }

    /// Token bytes are stored as they came: the column has no text affinity conversion for a blob.
    pub fn cursor_token(&self, key: &str) -> Result<Option<ChangeToken>, DbError> {
        self.db.read(|connection| {
            Ok(connection
                .query_row("SELECT value FROM cursor WHERE key = ?1", [key], |row| {
                    row.get::<_, Vec<u8>>(0)
                })
                .optional()?
                .map(ChangeToken))
        })
    }

    pub fn set_cursor_token(&self, key: &str, token: &ChangeToken) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "INSERT OR REPLACE INTO cursor (key, value) VALUES (?1, ?2)",
                params![key, token.0],
            )?;
            Ok(())
        })
    }

    /// Stores listed assets as `new`, each under its chosen upload name. An asset already stored under another token
    /// may have been edited, so it is `new` again. An uploaded one keeps its name, hash and ids: the token also moves
    /// without an edit, and the next hashing tells ([`Self::mark_unchanged`]). An edit not yet uploaded keeps its name
    /// too. The same token again changes nothing.
    pub fn store_listed(&self, descriptors: &[AssetDescriptor]) -> Result<(), DbError> {
        self.db.write(|transaction| {
            let mut upsert = transaction.prepare(&format!(
                "INSERT INTO asset (asset_id, change_token, size, date_taken, upload_name, \
                 content_identifier, group_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
                 ON CONFLICT (asset_id) DO UPDATE SET change_token = excluded.change_token, \
                 size = excluded.size, date_taken = excluded.date_taken, needs_download = 0, needs_space = 0, \
                 failures = 0, \
                 content_identifier = excluded.content_identifier, group_id = excluded.group_id, \
                 upload_name = CASE WHEN {ON_THE_SERVER} OR asset.original_id IS NOT NULL \
                 THEN asset.upload_name ELSE excluded.upload_name END, \
                 content_hash = CASE WHEN {ON_THE_SERVER} THEN asset.content_hash END, \
                 node_id = CASE WHEN {ON_THE_SERVER} THEN asset.node_id END, \
                 revision_id = CASE WHEN {ON_THE_SERVER} THEN asset.revision_id END, \
                 client_key = NULL, state = 'new' \
                 WHERE asset.change_token IS NOT excluded.change_token"
            ))?;
            let mut taken = transaction.prepare(NAME_TAKEN)?;
            for descriptor in descriptors {
                upsert.execute(params![
                    descriptor.asset_id,
                    descriptor.change_token.0,
                    size_of(descriptor)?,
                    descriptor.date_taken,
                    chosen_name(&mut taken, descriptor)?,
                    descriptor.content_identifier,
                    descriptor.group_id,
                ])?;
            }
            Ok(())
        })
    }

    /// Stores assets of a visible-id diff as `new`. A stored asset is left as it is, unless it had ended as gone: it
    /// is visible again (shared again, or its album chosen again), so it waits for its upload again.
    pub fn store_unknown(&self, descriptors: &[AssetDescriptor]) -> Result<(), DbError> {
        self.db.write(|transaction| {
            let mut insert = transaction.prepare(
                "INSERT INTO asset (asset_id, change_token, size, date_taken, upload_name, \
                 content_identifier, group_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) \
                 ON CONFLICT (asset_id) DO UPDATE SET client_key = NULL, state = 'new', needs_download = 0, \
                 needs_space = 0, \
                 content_hash = CASE WHEN asset.client_key IS NULL THEN asset.content_hash END \
                 WHERE asset.state = 'skipped_gone'",
            )?;
            let mut taken = transaction.prepare(NAME_TAKEN)?;
            for descriptor in descriptors {
                insert.execute(params![
                    descriptor.asset_id,
                    descriptor.change_token.0,
                    size_of(descriptor)?,
                    descriptor.date_taken,
                    chosen_name(&mut taken, descriptor)?,
                    descriptor.content_identifier,
                    descriptor.group_id,
                ])?;
            }
            Ok(())
        })
    }

    /// The ids of `ids` that have no row, or one that ended as gone, or whose group has a resource that did. The last
    /// is for PhotoKit: a photo is listed by one id only, and describing that id brings its other resources back.
    pub fn unknown_ids(&self, ids: &[i64]) -> Result<Vec<i64>, DbError> {
        self.db.read(|connection| {
            let gone: HashSet<String> = connection
                .prepare(
                    "SELECT group_id FROM asset WHERE state = 'skipped_gone' AND group_id IS NOT NULL",
                )?
                .query_map([], |row| row.get(0))?
                .collect::<Result<_, _>>()?;
            let mut lookup = connection.prepare(
                "SELECT group_id FROM asset WHERE asset_id = ?1 AND state <> 'skipped_gone'",
            )?;
            let mut unknown = Vec::new();
            for id in ids {
                let group = lookup
                    .query_row([id], |row| row.get::<_, Option<String>>(0))
                    .optional()?;
                match group {
                    Some(group) if !group.as_ref().is_some_and(|group| gone.contains(group)) => {}
                    _ => unknown.push(*id),
                }
            }
            Ok(unknown)
        })
    }

    /// The content hash, the key and the name become durable before the asset's upload starts. The revision of an
    /// earlier upload stays as the original of this one.
    pub fn mark_hashed(
        &self,
        asset_id: i64,
        name: &str,
        file_hash: &FileHash,
        client_key: Uuid,
    ) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "UPDATE asset SET content_hash = ?2, client_key = ?3, upload_name = ?4, node_id = NULL, \
                 original_id = coalesce(original_id, revision_id), revision_id = NULL, \
                 state = 'uploading' WHERE asset_id = ?1",
                params![asset_id, file_hash.as_bytes(), client_key.as_bytes(), name],
            )?;
            Ok(())
        })
    }

    /// The stored hash no longer describes the file: the asset waits to be hashed anew. One that was not hashed yet
    /// waits already, and may hold the hash of what the server has.
    pub fn mark_unhashed(&self, asset_id: i64) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "UPDATE asset SET content_hash = NULL, client_key = NULL, state = 'new' \
                 WHERE asset_id = ?1 AND state = 'uploading'",
                [asset_id],
            )?;
            Ok(())
        })
    }

    /// The asset was listed again with the content the server already got: it is `uploaded` again, and nothing is
    /// sent. The user may have moved or deleted that file since.
    pub fn mark_unchanged(&self, asset_id: i64, client_key: Uuid) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "UPDATE asset SET client_key = ?2, state = 'uploaded' WHERE asset_id = ?1",
                params![asset_id, client_key.as_bytes().to_vec()],
            )?;
            Ok(())
        })
    }

    /// Marks the acknowledged assets `uploaded` in one transaction. An asset edited meanwhile has no key and is
    /// not touched.
    pub fn mark_uploaded(&self, done: &[Acknowledged]) -> Result<(), DbError> {
        self.db.write(|transaction| {
            let mut update = transaction.prepare(
                "UPDATE asset SET state = 'uploaded', node_id = ?2, revision_id = ?3 \
                 WHERE client_key = ?1 AND state = 'uploading'",
            )?;
            for ack in done {
                update.execute(params![
                    ack.client_key.as_bytes().to_vec(),
                    id_bytes(ack.node_id),
                    id_bytes(ack.revision_id),
                ])?;
            }
            Ok(())
        })
    }

    pub fn mark_ended(&self, asset_id: i64, end: AssetEnd) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "UPDATE asset SET state = ?2, failures = failures + (?2 = 'failed') WHERE asset_id = ?1",
                params![asset_id, end.state()],
            )?;
            Ok(())
        })
    }

    /// Ends the assets whose upload a batch entry refused. An asset edited meanwhile has no key and is not touched.
    pub fn mark_ended_by_key(&self, ended: &[(Uuid, AssetEnd)]) -> Result<(), DbError> {
        self.db.write(|transaction| {
            let mut update = transaction.prepare(
                "UPDATE asset SET state = ?2, failures = failures + (?2 = 'failed') \
                 WHERE client_key = ?1 AND state = 'uploading'",
            )?;
            for (key, end) in ended {
                update.execute(params![key.as_bytes().to_vec(), end.state()])?;
            }
            Ok(())
        })
    }

    /// Puts the `failed` assets that have retries left back to `new`: each has one more try per call, `retries` of
    /// them after the first failure.
    pub fn retry_failed(&self, retries: u32) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "UPDATE asset SET state = 'new', needs_download = 0, needs_space = 0, client_key = NULL, \
                 content_hash = CASE WHEN client_key IS NULL THEN content_hash END \
                 WHERE state = 'failed' AND failures <= ?1",
                [retries],
            )?;
            Ok(())
        })
    }

    pub fn counts(&self) -> Result<AssetCounts, DbError> {
        self.db.read(|connection| {
            let count =
                |value: i64| u64::try_from(value).map_err(|_| DbError::Malformed("asset count"));
            let mut counts = AssetCounts {
                visible: count(
                    connection.query_row("SELECT count(*) FROM asset", [], |row| row.get(0))?,
                )?,
                ..AssetCounts::default()
            };
            let mut statement =
                connection.prepare("SELECT state, count(*) FROM asset GROUP BY state")?;
            let rows = statement
                .query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            for (state, value) in rows {
                let slot = match state.as_str() {
                    "uploaded" => &mut counts.uploaded,
                    "new" | "hashing" | "uploading" => &mut counts.pending,
                    "skipped_gone" => &mut counts.gone,
                    "skipped_name" => &mut counts.name,
                    "skipped_size" => &mut counts.size,
                    "failed" => &mut counts.failed,
                    _ => return Err(DbError::Malformed("asset state")),
                };
                *slot += count(value)?;
            }
            Ok(counts)
        })
    }

    /// A new run starts: the pause and the last error of the run before are no longer true.
    pub fn begin_run(&self) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "DELETE FROM cursor WHERE key IN (?1, ?2, ?3, ?4, ?5)",
                [
                    PAUSED_KEY,
                    ERROR_MESSAGE_KEY,
                    ERROR_ID_KEY,
                    STORAGE_USED_KEY,
                    STORAGE_TOTAL_KEY,
                ],
            )?;
            Ok(())
        })
    }

    pub fn set_paused(&self, reason: &str) -> Result<(), DbError> {
        self.set_cursor_text(PAUSED_KEY, reason)
    }

    pub fn paused(&self) -> Result<Option<String>, DbError> {
        self.cursor_text(PAUSED_KEY)
    }

    pub fn set_last_error(&self, error: &StoredError) -> Result<(), DbError> {
        self.db.write(|transaction| {
            let mut put = transaction
                .prepare("INSERT OR REPLACE INTO cursor (key, value) VALUES (?1, ?2)")?;
            put.execute(params![ERROR_MESSAGE_KEY, error.message])?;
            put.execute(params![ERROR_ID_KEY, error.correlation_id])?;
            Ok(())
        })
    }

    pub fn last_error(&self) -> Result<Option<StoredError>, DbError> {
        let (message, id) = (
            self.cursor_text(ERROR_MESSAGE_KEY)?,
            self.cursor_text(ERROR_ID_KEY)?,
        );
        match (message, id) {
            (Some(message), Some(correlation_id)) => Ok(Some(StoredError {
                message,
                correlation_id,
            })),
            (None, None) => Ok(None),
            _ => Err(DbError::Malformed("last error")),
        }
    }

    pub fn asset_of_key(&self, client_key: Uuid) -> Result<Option<i64>, DbError> {
        self.db.read(|connection| {
            Ok(connection
                .query_row(
                    "SELECT asset_id FROM asset WHERE client_key = ?1",
                    [client_key.as_bytes().to_vec()],
                    |row| row.get(0),
                )
                .optional()?)
        })
    }
}
