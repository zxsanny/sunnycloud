//! `MovedFiles::mark_in_tx` runs in the caller's transaction, which is in system scope; only files on
//! `scripts/ci/run-system-allowlist.txt` may open one.

use contracts::MovedFiles as _;
use sc_clock::Clock as _;
use sc_testdb::clock_at_start;
use sunnycloud_blobstore::MovedOutFiles;
use uuid::Uuid;

use crate::stored::support::Rig;

pub async fn mark(rig: &Rig, moved: &MovedOutFiles, blob: Uuid) -> bool {
    let now = clock_at_start().now_utc();
    rig.api
        .run_system("test_mark", async |tx| {
            moved.mark_in_tx(tx, blob, now).await
        })
        .await
        .expect("mark")
}
