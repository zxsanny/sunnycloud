//! The account a checkpoint describes. Its rows say what that account's server has, so they mean nothing for another
//! one: without this check a phone signed in to a second account would show old photos as backed up there.

use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use super::{CheckpointDb, DbError};

/// The id of the account's root folder, which is unique on every server.
const ACCOUNT_ROOT_KEY: &str = "account_root";
const DEVICE_ID_KEY: &str = "device_id";
const DEVICE_LABEL_KEY: &str = "device_label";
/// The node id of `Camera Uploads/<device label>/`.
pub const CAMERA_FOLDER_KEY: &str = "camera_folder";
/// Set once the whole folder was listed (`server_file`).
pub(super) const SERVER_LISTED_KEY: &str = "server_listed";

impl CheckpointDb {
    /// Makes this the checkpoint of the account with `root`: rows of another account are dropped, and a new device
    /// label gives up the folder of the old one and what was listed of it. Answers the device id, which is made once per account.
    pub(crate) fn bind_account(
        &self,
        root: Uuid,
        device_label: &str,
        new_device_id: Uuid,
    ) -> Result<Uuid, DbError> {
        self.write(|transaction| {
            let stored = |key: &str| -> Result<Option<String>, DbError> {
                Ok(transaction
                    .query_row("SELECT value FROM cursor WHERE key = ?1", [key], |row| {
                        row.get(0)
                    })
                    .optional()?)
            };
            let root = root.to_string();
            if stored(ACCOUNT_ROOT_KEY)?.is_some_and(|known| known != root) {
                transaction.execute_batch(
                    "DELETE FROM asset; DELETE FROM server_file; DELETE FROM session; DELETE FROM batch; \
                     DELETE FROM cursor;",
                )?;
            }
            if stored(DEVICE_LABEL_KEY)?.is_some_and(|known| known != device_label) {
                transaction.execute(
                    "DELETE FROM cursor WHERE key IN (?1, ?2)",
                    [CAMERA_FOLDER_KEY, SERVER_LISTED_KEY],
                )?;
            }
            let device_id = match stored(DEVICE_ID_KEY)? {
                Some(text) => {
                    Uuid::parse_str(&text).map_err(|_| DbError::Malformed("device id"))?
                }
                None => new_device_id,
            };
            let device = device_id.to_string();
            for (key, value) in [
                (ACCOUNT_ROOT_KEY, root.as_str()),
                (DEVICE_LABEL_KEY, device_label),
                (DEVICE_ID_KEY, device.as_str()),
            ] {
                transaction.execute(
                    "INSERT OR REPLACE INTO cursor (key, value) VALUES (?1, ?2)",
                    params![key, value],
                )?;
            }
            Ok(device_id)
        })
    }
}
