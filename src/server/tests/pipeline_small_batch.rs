//! AZ-3656 (E-22/p04), flow F5 through the real `sunnycloud serve` binary on PostgreSQL 18 and a blob volume over
//! HTTP: the zero-byte file committed through the staged path and the batch limit (AC-4). The 200-file batch with one
//! feed advance (AC-1), the stored response on a replay (AC-2), per-entry failures (AC-3), staged expiry from the
//! scheduler (AC-5) and the scheduled receipt janitor (AC-6) are proved by the component tests `batch_commit.rs`,
//! `batch_replay.rs`, `real_plan.rs`, `reaper.rs` and `receipt_janitor.rs` in `03_transfer`.

mod pipeline_support;
mod root_support;
mod serve_support;

use pipeline_support::{File, Pipeline, entries, entry};
use serde_json::Value;
use uuid::Uuid;

fn statuses(result: &Value) -> Vec<String> {
    result["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .map(|entry| match entry["status"].as_str() {
            Some("entry_error") => entry["code"].as_str().unwrap_or_default().to_owned(),
            other => other.unwrap_or_default().to_owned(),
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac4_a_zero_byte_file_commits_through_the_staged_path_and_an_oversized_batch_is_422() {
    // Arrange
    let pipeline = Pipeline::start(&[("batch_max_entries", "50")]).await;
    let folder = pipeline.folder("ac4");
    let empty = File::new("empty.txt", 0, 1);
    let oversized: Vec<Value> = (0..51)
        .map(|index| entry(Uuid::new_v4(), folder, &format!("over-{index}")))
        .collect();

    // Act
    let staged = pipeline.stage(&empty);
    let committed = pipeline.commit_batch(Uuid::new_v4(), &entries(&[empty], folder));
    let too_large = pipeline.commit_batch(Uuid::new_v4(), &oversized);

    // Assert
    assert_eq!(staged.status, 200, "{staged:?}");
    assert_eq!(staged.json()["size"], 0);
    assert_eq!(statuses(&committed.json()), ["committed"]);
    let listing = pipeline.children(folder);
    assert_eq!(listing.len(), 1, "{listing:?}");
    assert_eq!(
        (listing[0]["name"].as_str(), listing[0]["size"].as_u64()),
        (Some("empty.txt"), Some(0))
    );
    assert_eq!(too_large.status, 422, "{too_large:?}");
    assert_eq!(too_large.json()["code"], "batch_too_large");
    pipeline.finish().await;
}
