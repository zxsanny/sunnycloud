//! AC-1: a file damaged or missing on the main server, found by a read or by the scrub, is repaired from a data
//! server's good copy: the same stored bytes again, the mark cleared, and one `blob_repaired` audit row naming the
//! data server it came from.

use contracts::CopySource as _;

use crate::repair::copy_support::{Env, data};
use crate::repair::support::{
    copy_all, damage_main, engine, lose_main, main_file, main_whole, marked, on_disk, repair,
    repaired_rows,
};

#[tokio::test]
async fn a_damaged_and_a_missing_main_file_are_repaired_from_a_data_server_and_audited_with_its_id()
{
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let damaged = env.committed(&data(1, 120_000)).await;
    let missing = env.committed(&data(2, 90_000)).await;
    copy_all(&env, &ds).await;
    let damaged_before = on_disk(&main_file(&env, damaged));
    let missing_before = on_disk(&main_file(&env, missing));
    damage_main(&env, damaged).await;
    lose_main(&env, missing).await;
    let engine = engine(&env, &ds);

    // Act
    let summary = repair(&engine).await;
    let needs_after = env
        .main
        .source
        .needs_repair(ds.id, None, 10)
        .await
        .expect("needs after the repair");

    // Assert
    assert_eq!((summary.offered, summary.repaired), (2, 2));
    assert!(
        main_whole(&env, damaged, &damaged_before).await,
        "same bytes again"
    );
    assert!(
        main_whole(&env, missing, &missing_before).await,
        "same bytes again"
    );
    assert!(!marked(&env, damaged).await && !marked(&env, missing).await);
    let mut rows = repaired_rows(&env).await;
    rows.sort();
    let mut expected = vec![(damaged, ds.id.to_string()), (missing, ds.id.to_string())];
    expected.sort();
    assert_eq!(
        rows, expected,
        "one audit row each, with the data server id"
    );
    assert!(needs_after.items.is_empty(), "nothing left to repair");
    drop((engine, ds));
    env.finish().await;
}
