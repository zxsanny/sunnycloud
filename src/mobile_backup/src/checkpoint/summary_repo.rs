//! What the status shows beside the counts: the account, its server and the last complete run. All of it goes with the account
//! (`bind_account`).

use rusqlite::params;

use super::{AssetStore, DbError};

const REDACTED_KEY: &str = "location_redacted";
const ACCOUNT_NAME_KEY: &str = "account_name";
const SERVER_TRUST_KEY: &str = "server_trust";
const LAST_BACKUP_KEY: &str = "last_backup_ms";
/// Deleted by `begin_run`, as the pause it belongs to.
pub(super) const STORAGE_USED_KEY: &str = "storage_used";
pub(super) const STORAGE_TOTAL_KEY: &str = "storage_total";

impl AssetStore {
    pub fn set_location_redacted(&self, redacted: bool) -> Result<(), DbError> {
        self.set_cursor_text(REDACTED_KEY, if redacted { "1" } else { "0" })
    }

    pub fn location_redacted(&self) -> Result<Option<bool>, DbError> {
        match self.cursor_text(REDACTED_KEY)?.as_deref() {
            None => Ok(None),
            Some("1") => Ok(Some(true)),
            Some("0") => Ok(Some(false)),
            Some(_) => Err(DbError::Malformed("location flag")),
        }
    }

    pub fn set_account_name(&self, name: &str) -> Result<(), DbError> {
        self.set_cursor_text(ACCOUNT_NAME_KEY, name)
    }

    pub fn account_name(&self) -> Result<Option<String>, DbError> {
        self.cursor_text(ACCOUNT_NAME_KEY)
    }

    pub fn set_server_trust(&self, trust: &str) -> Result<(), DbError> {
        self.set_cursor_text(SERVER_TRUST_KEY, trust)
    }

    pub fn server_trust(&self) -> Result<Option<String>, DbError> {
        self.cursor_text(SERVER_TRUST_KEY)
    }

    pub fn set_last_backup(&self, unix_ms: i64) -> Result<(), DbError> {
        self.set_cursor_text(LAST_BACKUP_KEY, &unix_ms.to_string())
    }

    pub fn last_backup(&self) -> Result<Option<i64>, DbError> {
        self.number(LAST_BACKUP_KEY)
    }

    /// `used` and `total` bytes of an account whose storage is full.
    pub fn set_storage(&self, used: u64, total: u64) -> Result<(), DbError> {
        self.db.write(|transaction| {
            for (key, value) in [(STORAGE_USED_KEY, used), (STORAGE_TOTAL_KEY, total)] {
                transaction.execute(
                    "INSERT OR REPLACE INTO cursor (key, value) VALUES (?1, ?2)",
                    params![key, value.to_string()],
                )?;
            }
            Ok(())
        })
    }

    pub fn storage(&self) -> Result<Option<(u64, u64)>, DbError> {
        let (used, total) = (
            self.number(STORAGE_USED_KEY)?,
            self.number(STORAGE_TOTAL_KEY)?,
        );
        Ok(used.zip(total))
    }

    fn number<T: std::str::FromStr>(&self, key: &str) -> Result<Option<T>, DbError> {
        self.cursor_text(key)?
            .map(|text| text.parse().map_err(|_| DbError::Malformed("number")))
            .transpose()
    }
}
