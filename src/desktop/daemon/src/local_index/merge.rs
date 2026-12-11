//! What the index keeps of a merge of a pair with the whole server folder.

use sync_core_proto::Cursor;

use super::repo::{kept_rows, meta, pairs};
use super::store::CURSOR_KEY;
use super::{IndexError, KeptRow, LocalIndexStore, MergeKind};

impl LocalIndexStore {
    /// The feed cannot say what changed: every pair has to be merged, and the feed goes on at `cursor`, the head of
    /// the feed from before the first merge. Stored together, so a pair that cannot be merged now keeps owing it.
    pub fn owe_merge(&self, kind: MergeKind, cursor: Cursor) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            pairs::owe_merge(&tx, kind)?;
            meta::set(&tx, CURSOR_KEY, &cursor.to_string())?;
            Ok(tx.commit()?)
        })
    }

    /// To be called before the server's folder is listed: the listing is newer than every row until now.
    pub fn start_merge(&self, pair_id: i64) -> Result<(), IndexError> {
        self.write(|conn| Ok(kept_rows::delete_all(conn, pair_id)?))
    }

    /// Stores what is left to apply after a merge. A row that arrived since [`Self::start_merge`] may be newer than
    /// the listing and stays.
    pub fn finish_merge(&self, pair_id: i64, rows: &[KeptRow]) -> Result<(), IndexError> {
        self.write(|conn| {
            let tx = conn.transaction()?;
            for row in rows {
                if kept_rows::get(&tx, pair_id, row.item.node_id)?.is_none() {
                    kept_rows::put(&tx, pair_id, row)?;
                }
            }
            pairs::merged(&tx, pair_id)?;
            Ok(tx.commit()?)
        })
    }
}
