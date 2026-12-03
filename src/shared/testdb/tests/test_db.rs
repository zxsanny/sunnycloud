//! The harness itself, against the real server: the connection count after the pools are dropped.

use sc_testdb::TestDb;

#[tokio::test]
async fn finish_reports_zero_connections_once_the_pools_are_dropped() {
    // Arrange
    let db = TestDb::clone_template().await;
    let api = db.api().await;
    let open_while_held = db.open_connections().await;

    // Act
    drop(api);
    let remaining = db.finish().await;

    // Assert
    assert!(open_while_held >= 1, "the pool held no connection");
    assert_eq!(remaining, 0);
}
