//! The assets that still wait for their upload, as the loop reads them.

use rusqlite::params;
use sync_core_proto::FileHash;
use uuid::Uuid;

use super::asset_repo::{HASH_LEN, PENDING};
use super::{AssetStore, DbError, id_of};

/// A pending asset. `hashed` is the content hash and `client_key` stored before its upload began; `uploaded` is the
/// content the server got before the asset was listed again, `original` the first revision it got.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAsset {
    pub asset_id: i64,
    pub upload_name: String,
    pub hashed: Option<(FileHash, Uuid)>,
    pub uploaded: Option<FileHash>,
    pub original: Option<Uuid>,
    /// iOS: links the resources of one photo; `None` on Android.
    pub group_id: Option<String>,
    pub content_identifier: Option<String>,
    /// The last try could not open the original for a reason that can pass.
    pub waits: bool,
}

/// Why an original that could not be opened still waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waits {
    /// It is in iCloud only.
    Download,
    /// The phone has no room for a copy of it.
    Space,
}

impl AssetStore {
    /// Up to `limit` pending assets with an id above `after`, in id order.
    pub fn pending_after(&self, after: i64, limit: usize) -> Result<Vec<PendingAsset>, DbError> {
        self.db.read(|connection| {
            let mut statement = connection.prepare(&format!(
                "SELECT asset_id, upload_name, state, content_hash, client_key, \
                 coalesce(original_id, revision_id), group_id, content_identifier, \
                 needs_download OR needs_space FROM asset \
                 WHERE asset_id > ?1 AND {PENDING} ORDER BY asset_id LIMIT ?2"
            ))?;
            let rows = statement
                .query_map(params![after, limit as i64], |row| {
                    Ok(Columns {
                        asset_id: row.get(0)?,
                        upload_name: row.get(1)?,
                        state: row.get(2)?,
                        hash: row.get(3)?,
                        key: row.get(4)?,
                        original: row.get(5)?,
                        group_id: row.get(6)?,
                        content_identifier: row.get(7)?,
                        waits: row.get(8)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            rows.into_iter().map(Columns::asset).collect()
        })
    }

    pub fn pending_count(&self) -> Result<u64, DbError> {
        self.count_pending("")
    }

    /// The pending assets whose original waits for a download from iCloud.
    pub fn waiting_download_count(&self) -> Result<u64, DbError> {
        self.count_pending(" AND needs_download = 1")
    }

    /// The pending assets whose original waits for free space on the phone.
    pub fn waiting_space_count(&self) -> Result<u64, DbError> {
        self.count_pending(" AND needs_space = 1")
    }

    fn count_pending(&self, and: &str) -> Result<u64, DbError> {
        self.db.read(|connection| {
            let count: i64 = connection.query_row(
                &format!("SELECT count(*) FROM asset WHERE {PENDING}{and}"),
                [],
                |row| row.get(0),
            )?;
            u64::try_from(count).map_err(|_| DbError::Malformed("asset count"))
        })
    }

    pub fn set_waits(&self, asset_id: i64, waits: Option<Waits>) -> Result<(), DbError> {
        self.db.write(|transaction| {
            transaction.execute(
                "UPDATE asset SET needs_download = ?2, needs_space = ?3 WHERE asset_id = ?1",
                params![
                    asset_id,
                    waits == Some(Waits::Download),
                    waits == Some(Waits::Space)
                ],
            )?;
            Ok(())
        })
    }
}

/// One row as stored.
struct Columns {
    asset_id: i64,
    upload_name: Option<String>,
    state: String,
    hash: Option<Vec<u8>>,
    key: Option<Vec<u8>>,
    original: Option<Vec<u8>>,
    group_id: Option<String>,
    content_identifier: Option<String>,
    waits: bool,
}

impl Columns {
    fn asset(self) -> Result<PendingAsset, DbError> {
        let hash = self
            .hash
            .map(|hash| {
                <[u8; HASH_LEN]>::try_from(hash.as_slice())
                    .map(FileHash::from)
                    .map_err(|_| DbError::Malformed("content hash"))
            })
            .transpose()?;
        let (hashed, uploaded) = match (self.state.as_str(), hash, self.key) {
            ("uploading", Some(hash), Some(key)) => {
                (Some((hash, id_of(&key, "client key")?)), None)
            }
            ("new", uploaded, _) => (None, uploaded),
            _ => (None, None),
        };
        Ok(PendingAsset {
            asset_id: self.asset_id,
            upload_name: self.upload_name.ok_or(DbError::Malformed("upload name"))?,
            hashed,
            uploaded,
            original: self
                .original
                .map(|id| id_of(&id, "original id"))
                .transpose()?,
            group_id: self.group_id,
            content_identifier: self.content_identifier,
            waits: self.waits,
        })
    }
}
