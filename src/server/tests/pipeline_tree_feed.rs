//! AZ-3659 (E-22/p07), flow F8, AC-5 through the real `sunnycloud serve` binary: a folder create and a rename each
//! stamp the change feed once and name the node. With the stamps of a delete (AC-4) and a move (AC-70) in
//! `pipeline_tree_conflicts.rs`, every node mutation of `TreeService` is shown to reach the feed.

mod pipeline_support;
mod root_support;
mod serve_support;

use std::collections::BTreeSet;

use pipeline_support::Pipeline;
use pipeline_support::feed::split;
use pipeline_support::tree::feed_nodes;
use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn ac5_a_folder_create_and_a_rename_each_advance_the_feed_by_one_and_name_the_node() {
    // Arrange
    let pipeline = Pipeline::start(&[]).await;
    let parent = pipeline.folder("ac5");
    let start = pipeline.feed_cursor();

    // Act
    let created = pipeline.subfolder(parent, "child");
    let after_create = pipeline.feed_cursor();
    let created_feed = pipeline.changes_since(&start);
    let renamed = pipeline.patch_node(created, &json!({"name": "renamed"}));
    let after_rename = pipeline.feed_cursor();
    let renamed_feed = pipeline.changes_since(&after_create);

    // Assert
    assert_eq!(renamed.status, 200, "{renamed:?}");
    assert_eq!(split(&after_create).1, split(&start).1 + 1);
    assert_eq!(split(&after_rename).1, split(&after_create).1 + 1);
    assert_eq!(feed_nodes(&created_feed), BTreeSet::from([created]));
    assert_eq!(created_feed[0]["name"], "child");
    assert_eq!(feed_nodes(&renamed_feed), BTreeSet::from([created]));
    assert_eq!(renamed_feed[0]["name"], "renamed");
    pipeline.finish().await;
}
