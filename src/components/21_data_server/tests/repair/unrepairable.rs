//! AC-3: with no good copy anywhere the file stays unavailable as today, the damage is reported on every side, and
//! nothing is deleted or overwritten.

use crate::repair::copy_support::{Env, data};
use crate::repair::support::{
    copy_all, copy_file, damage_main, engine, flip, lose_main, main_file, marked, on_disk, repair,
    repaired_rows, self_check,
};

#[tokio::test]
async fn with_every_copy_bad_or_none_at_all_nothing_is_repaired_and_every_file_stays_as_it_is() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let everywhere_bad = env.committed(&data(20, 80_000)).await;
    copy_all(&env, &ds).await;
    // Written after the copy: the data server has no copy of it.
    let nowhere = env.committed(&data(21, 50_000)).await;
    damage_main(&env, everywhere_bad).await;
    lose_main(&env, nowhere).await;
    flip(&copy_file(&ds, everywhere_bad));
    let main_bad = on_disk(&main_file(&env, everywhere_bad));
    let copy_bad = on_disk(&copy_file(&ds, everywhere_bad));
    let engine = engine(&env, &ds);

    // Act
    let repaired = repair(&engine).await;
    let checked = self_check(&engine).await;

    // Assert
    assert_eq!(
        (repaired.offered, repaired.repaired),
        (0, 0),
        "a failing copy is never offered"
    );
    assert_eq!(
        (checked.damaged, checked.refetched),
        (1, 0),
        "reported, not repaired"
    );
    assert_eq!(on_disk(&main_file(&env, everywhere_bad)), main_bad);
    assert_eq!(on_disk(&copy_file(&ds, everywhere_bad)), copy_bad);
    assert!(on_disk(&main_file(&env, nowhere)).is_empty());
    assert!(marked(&env, everywhere_bad).await && marked(&env, nowhere).await);
    assert!(repaired_rows(&env).await.is_empty());
    drop((engine, ds));
    env.finish().await;
}
