//! AC-8: two data servers enrolled with one main server copy side by side; each keeps its own staging, position and
//! full or paused state under its own id, and one being full, off or revoked changes nothing for the other.

use contracts::CopySource as _;
use sunnycloud_data_server::CopySettings;

use crate::copy::link::Down;
use crate::copy::support::{Env, data, settings};

#[tokio::test]
async fn one_data_server_full_off_or_revoked_leaves_the_other_copying() {
    // Arrange
    let env = Env::new().await;
    let full = env.data_server("full").await;
    let other = env.data_server("other").await;
    let files = [
        env.committed(&data(60, 40_000)).await,
        env.committed(&data(61, 40_000)).await,
    ];
    let full_engine = env.engine(
        &full,
        CopySettings {
            space_limit: Some(full.gauge.held()),
            ..settings()
        },
    );
    let other_engine = env.engine(&other, settings());

    // Act
    let full_report = full_engine.copy_step(10).await.expect("full server step");
    let other_report = other_engine.copy_step(10).await.expect("other server step");
    // The full one goes off (its link down, no steps), then is revoked; the other keeps copying new files.
    full.link.state().main_down = Some(Down::Unreachable);
    let off = full_engine.copy_step(10).await;
    let while_off = env.committed(&data(62, 40_000)).await;
    let other_while_off = other_engine.copy_step(10).await.expect("other while off");
    env.revoke(full.id).await;
    full.link.state().main_down = None;
    let after_revoke = env.committed(&data(63, 40_000)).await;
    let other_after_revoke = other_engine
        .copy_step(10)
        .await
        .expect("other after revoke");

    // Assert
    assert!(full_report.stopped_full);
    assert_eq!(
        (full_report.verified, full_report.waiting_for_space),
        (0, 2)
    );
    assert!(off.is_err());
    assert_eq!(
        (other_report.verified, other_report.stopped_full),
        (2, false)
    );
    assert_eq!(other_while_off.verified, 1);
    assert_eq!(other_after_revoke.verified, 1);
    for blob_id in files.iter().chain([&while_off, &after_revoke]) {
        assert!(other.holds(&env, *blob_id).await);
        assert!(!full.holds(&env, *blob_id).await);
    }
    let revoked_page = env
        .main
        .source
        .wanted(full.id, None, 100)
        .await
        .expect("wanted list of a revoked server");
    assert!(revoked_page.items.is_empty() && revoked_page.next.is_none());
    drop((full_engine, other_engine, full, other));
    env.finish().await;
}
