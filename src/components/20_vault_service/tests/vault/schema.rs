//! AC-3 (the root belongs to the same account) of the vault migration, as the migrator role on a real PostgreSQL 18.

use sqlx::Connection;
use uuid::Uuid;

use crate::harness::{Harness, account_with_folder, sqlstate, vault};

const FOREIGN_KEY_VIOLATION: &str = "23503";

#[tokio::test]
async fn a_vault_cannot_name_the_folder_of_another_account_as_root() {
    // Arrange
    let harness = Harness::new().await;
    let mut conn = harness.fixture_conn().await;
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    account_with_folder(&mut conn, a).await;
    let folder_of_b = account_with_folder(&mut conn, b).await;

    // Act
    let crossed = vault(&mut conn, a, folder_of_b).await;

    // Assert
    let error = crossed.expect_err("composite foreign key");
    assert_eq!(sqlstate(&error), FOREIGN_KEY_VIOLATION);
    conn.close().await.expect("close fixture connection");
    harness.finish().await;
}
