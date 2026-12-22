//! Runs the account hook as 01 does: inside one system-scope transaction.

use contracts::LifecycleError;
use sc_db::{Db, DbTx, RunError};

pub async fn in_system_scope(
    db: &Db,
    hook: impl AsyncFn(&mut DbTx) -> Result<(), LifecycleError>,
) -> Result<(), RunError<LifecycleError>> {
    db.run_system("test_account_hook", async |tx| hook(tx).await)
        .await
}
