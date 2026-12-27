//! What the repair tests add to the copy tests' main server and data servers: copies made by the real copy engine,
//! damage done to a stored file on disk (one byte changed, or the file removed), the main server's unavailable mark
//! read back, and its `blob_repaired` audit rows.

use std::fs;
use std::path::PathBuf;

use contracts::{CopyStepSummary, RepairStepSummary, SelfCheckSummary, StoredBlobs as _};
use sc_testdb::MIGRATOR;
use sqlx::Connection;
use sunnycloud_blobstore::blob_path;
use sunnycloud_data_server::CopyEngine;
use uuid::Uuid;

use crate::repair::copy_support::{DataServer, Env, settings};

/// The engine of `server` as at a (re)start.
pub fn engine(env: &Env, server: &DataServer) -> CopyEngine {
    env.engine(server, settings())
}

/// Copies every file the main server lists, through the real copy engine.
pub async fn copy_all(env: &Env, server: &DataServer) -> CopyStepSummary {
    engine(env, server)
        .copy_step(1_000)
        .await
        .expect("copy step")
}

pub async fn repair(engine: &CopyEngine) -> RepairStepSummary {
    engine.repair_step(100).await.expect("repair step")
}

pub async fn self_check(engine: &CopyEngine) -> SelfCheckSummary {
    engine.self_check_step(100).await.expect("self-check step")
}

/// The main server's file of `blob_id` on disk.
pub fn main_file(env: &Env, blob_id: Uuid) -> PathBuf {
    blob_path(&env.scratch.join("main").join("volume"), blob_id)
}

/// The data server's copy of `blob_id` on disk.
pub fn copy_file(server: &DataServer, blob_id: Uuid) -> PathBuf {
    let root = server.staging.parent().expect("data server root");
    blob_path(&root.join("volume"), blob_id)
}

/// Changes one byte in the middle of the file, as a bad sector or a stray write would.
pub fn flip(path: &PathBuf) {
    let mut bytes = fs::read(path).expect("stored file");
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x01;
    fs::write(path, bytes).expect("damaged file");
}

/// The file's stored bytes as they lie on disk; empty when absent.
pub fn on_disk(path: &PathBuf) -> Vec<u8> {
    match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => panic!("stored file: {error}"),
    }
}

/// The main server's file is damaged and its reader marked it (AC-1: found by a read).
pub async fn damage_main(env: &Env, blob_id: Uuid) {
    flip(&main_file(env, blob_id));
    env.mark_unavailable(blob_id).await;
}

/// The main server's file is missing and marked (found by the scrub).
pub async fn lose_main(env: &Env, blob_id: Uuid) {
    fs::remove_file(main_file(env, blob_id)).expect("main file removed");
    env.mark_unavailable(blob_id).await;
}

/// Whether the main server still marks the file unavailable.
pub async fn marked(env: &Env, blob_id: Uuid) -> bool {
    let mut conn = env.db.admin().await;
    let marked: bool =
        sqlx::query_scalar("SELECT unavailable_at IS NOT NULL FROM blobs WHERE id = $1")
            .bind(blob_id)
            .fetch_one(&mut conn)
            .await
            .expect("blob row");
    conn.close().await.expect("close admin connection");
    marked
}

/// The `blob_repaired` audit rows: subject id and the data server id of the detail.
pub async fn repaired_rows(env: &Env) -> Vec<(Uuid, String)> {
    let mut conn = env.db.conn_as(MIGRATOR).await;
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT subject_id, detail->>'data_server' FROM audit_log \
         WHERE event = 'blob_repaired' AND subject_type = 'blob' ORDER BY id",
    )
    .fetch_all(&mut conn)
    .await
    .expect("audit rows");
    conn.close().await.expect("close owner connection");
    rows
}

/// The main server's stored file passes its own check again: same stored bytes as before the damage.
pub async fn main_whole(env: &Env, blob_id: Uuid, before: &[u8]) -> bool {
    env.main.stored.stored_len(blob_id).await.is_ok() && on_disk(&main_file(env, blob_id)) == before
}

/// The bytes of `data_server_id`'s offer of `blob_id` that the main server holds staged, 0 when none.
pub fn main_staged(env: &Env, data_server_id: Uuid, blob_id: Uuid) -> u64 {
    let path = env
        .scratch
        .join("main")
        .join("offers")
        .join(data_server_id.to_string())
        .join(format!("{blob_id}.part"));
    match fs::metadata(path) {
        Ok(meta) => meta.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
        Err(error) => panic!("main staged file: {error}"),
    }
}
