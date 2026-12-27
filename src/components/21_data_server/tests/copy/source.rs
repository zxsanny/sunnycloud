//! The main server's copy source: the wanted list pages every committed and retained file in blob id order with its
//! stored length, names the main server as holder only while its own copy is usable, and hands stored bytes, whole
//! or by range, exactly as stored, to enrolled data servers only.

use contracts::{ByteRange, CopySource as _, CopySourceError, Holder, StoredBlobs as _};
use uuid::Uuid;

use crate::copy::link::read_all;
use crate::copy::support::{Env, data};

#[tokio::test]
async fn the_wanted_list_pages_in_id_order_with_stored_lengths_and_the_main_server_as_holder() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let mut files = Vec::new();
    for seed in 0..5 {
        files.push(
            env.committed(&data(70 + seed, 1_000 * (seed as usize + 1)))
                .await,
        );
    }
    files.sort();
    env.mark_unavailable(files[4]).await;
    let source = &env.main.source;

    // Act
    let first = source.wanted(ds.id, None, 2).await.expect("page 1");
    let second = source.wanted(ds.id, first.next, 2).await.expect("page 2");
    let third = source.wanted(ds.id, second.next, 2).await.expect("page 3");

    // Assert
    let listed: Vec<Uuid> = [&first, &second, &third]
        .iter()
        .flat_map(|page| page.items.iter().map(|item| item.blob_id))
        .collect();
    assert_eq!(listed, files);
    assert_eq!(first.next, Some(files[1]));
    assert_eq!(third.next, None);
    for item in first.items.iter().chain(&second.items) {
        assert_eq!(item.holders, vec![Holder::Main]);
        assert_eq!(item.master_key_id, 1);
        let stored = env
            .main
            .stored
            .stored_len(item.blob_id)
            .await
            .expect("main length");
        assert_eq!(item.stored_len, stored);
    }
    assert!(
        third.items[0].holders.is_empty(),
        "a damaged main copy is not handed out"
    );
    drop(ds);
    env.finish().await;
}

#[tokio::test]
async fn stored_bytes_go_to_enrolled_data_servers_only_and_never_for_an_upload_in_progress() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let revoked = env.data_server("revoked").await;
    env.revoke(revoked.id).await;
    let blob_id = env.committed(&data(80, 90_000)).await;
    let in_progress = env.uploading(10_000).await;
    let damaged = env.committed(&data(81, 1_000)).await;
    env.mark_unavailable(damaged).await;
    let source = &env.main.source;
    let whole = env.main_bytes(blob_id).await;

    // Act
    let range = read_all(
        source
            .open_stored(
                ds.id,
                blob_id,
                Some(ByteRange {
                    start: 100,
                    end: 4_199,
                }),
            )
            .await
            .expect("range"),
    )
    .await;
    let all = read_all(
        source
            .open_stored(ds.id, blob_id, None)
            .await
            .expect("whole"),
    )
    .await;
    let past_end = source
        .open_stored(
            ds.id,
            blob_id,
            Some(ByteRange {
                start: whole.len() as u64,
                end: whole.len() as u64 + 10,
            }),
        )
        .await;
    let refused = [
        source.open_stored(revoked.id, blob_id, None).await,
        source.open_stored(Uuid::new_v4(), blob_id, None).await,
        source.open_stored(ds.id, in_progress, None).await,
        source.open_stored(ds.id, damaged, None).await,
    ];
    let revoked_page = source
        .wanted(revoked.id, None, 10)
        .await
        .expect("revoked page");
    let unknown_page = source
        .wanted(Uuid::new_v4(), None, 10)
        .await
        .expect("unknown page");

    // Assert
    assert_eq!(range, whole[100..4_200]);
    assert_eq!(all, whole);
    assert!(matches!(
        past_end,
        Err(CopySourceError::RangeNotSatisfiable)
    ));
    for result in refused {
        assert!(matches!(result, Err(CopySourceError::NotAvailable)));
    }
    for page in [revoked_page, unknown_page] {
        assert!(page.items.is_empty() && page.next.is_none());
    }
    drop((ds, revoked));
    env.finish().await;
}

#[tokio::test]
async fn files_of_an_account_being_deleted_are_neither_listed_nor_handed_out() {
    // Arrange
    let env = Env::new().await;
    let ds = env.data_server("ds").await;
    let kept = env.committed(&data(84, 6_000)).await;
    let leaving = crate::copy::support::account(&env.db).await;
    let removed = env.committed_for(leaving, &data(85, 6_000)).await;
    env.db
        .admin_exec(&format!(
            "UPDATE accounts SET state = 'deleting' WHERE id = '{leaving}'"
        ))
        .await;
    let source = &env.main.source;

    // Act
    let page = source.wanted(ds.id, None, 10).await.expect("wanted page");
    let handed_kept = source.open_stored(ds.id, kept, None).await;
    let handed_removed = source.open_stored(ds.id, removed, None).await;

    // Assert
    let listed: Vec<Uuid> = page.items.iter().map(|item| item.blob_id).collect();
    assert_eq!(listed, vec![kept]);
    assert!(handed_kept.is_ok());
    assert!(matches!(handed_removed, Err(CopySourceError::NotAvailable)));
    drop(ds);
    env.finish().await;
}
