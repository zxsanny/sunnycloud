//! AC-7: only the holders the wanted list names are asked, by file id and byte range, in their order; when one fails
//! the next takes over from the same byte.

use contracts::Holder;
use uuid::Uuid;

use crate::copy::link::Down;
use crate::copy::support::{Env, data, settings};

#[tokio::test]
async fn the_next_listed_source_takes_over_and_an_unlisted_one_is_never_asked() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let files = [
        env.committed(&data(50, 150_000)).await,
        env.committed(&data(51, 10_000)).await,
    ];
    let (failing, unlisted) = (
        Holder::DataServer(Uuid::new_v4()),
        Holder::DataServer(Uuid::new_v4()),
    );
    {
        let mut link = ds.link.state();
        link.reachable.extend([failing, unlisted]);
        link.listed = Some(vec![failing, Holder::Main]);
        link.holder_down = vec![(failing, Down::Unreachable)];
    }
    let engine = env.engine(&ds, settings());

    // Act
    let report = engine.copy_step(10).await.expect("copy");

    // Assert
    assert_eq!(report.verified, 2);
    let ranges = ds.link.state().ranges.clone();
    for blob_id in files {
        let asked: Vec<Holder> = ranges
            .iter()
            .filter(|(_, id, _)| *id == blob_id)
            .map(|(holder, _, _)| *holder)
            .collect();
        assert_eq!(
            asked.first(),
            Some(&failing),
            "the first listed source first"
        );
        assert!(asked.contains(&Holder::Main), "then the next listed source");
        assert!(ds.holds(&env, blob_id).await);
    }
    assert!(
        ranges.iter().all(|(holder, _, _)| *holder != unlisted),
        "an unlisted source is never asked"
    );
    drop((engine, ds));
    env.finish().await;
}

#[tokio::test]
async fn a_source_cut_midway_hands_over_to_the_next_one_at_the_same_byte() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let blob_id = env.committed(&data(52, 200_000)).await;
    let other = Holder::DataServer(Uuid::new_v4());
    {
        let mut link = ds.link.state();
        link.reachable.push(other);
        link.listed = Some(vec![other, Holder::Main]);
        link.cut_next_after = Some(25_000);
    }
    let engine = env.engine(&ds, settings());

    // Act
    let report = engine.copy_step(10).await.expect("copy");

    // Assert
    assert_eq!(report.verified, 1);
    let ranges = ds.link.state().ranges.clone();
    assert_eq!(ranges[0].0, other);
    assert_eq!((ranges[1].0, ranges[1].2.start), (Holder::Main, 25_000));
    assert!(ds.holds(&env, blob_id).await);
    drop((engine, ds));
    env.finish().await;
}
