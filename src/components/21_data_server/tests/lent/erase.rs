//! What is erased on a lent computer, and when: a deleted account at once, a deleted file after 30 days, nothing by
//! mistake.

use contracts::{
    AccountLifecycleHook, Actor, LentCopies, LentEraseStop, LentFile, LentWork, StorageLending,
};
use uuid::Uuid;

use crate::lent::support::{DAY, PLENTY, Site, data};

#[tokio::test]
async fn a_deleted_accounts_copies_are_ordered_erased_at_once_also_during_a_stop() {
    // Arrange
    let site = Site::new().await;
    let mut machine = site.machine().await;
    let leaving = site.person().await.account_id;
    let theirs = site.env.committed_for(leaving, &data(1, 5_000)).await;
    let other = site.env.committed(&data(2, 5_000)).await;
    site.step().await;
    site.sync(&mut machine).await;
    site.env
        .db
        .admin_exec("INSERT INTO storage_erase_stops (stopped_at) VALUES ('2026-11-05T12:00:00Z')")
        .await;

    // Act
    site.lending.erase_batch(leaving, 10).await.expect("erase");
    let ordered = site.work(&machine).await.erase;
    let repeated = site.work(&machine).await.erase;
    site.copies
        .erased(machine.id, &[theirs, other])
        .await
        .expect("erased");

    // Assert
    assert_eq!(ordered, vec![theirs]);
    assert_eq!(repeated, vec![theirs]);
    assert_eq!(
        site.rows(&machine, "true").await,
        1,
        "the other copy stays on record"
    );
    site.finish().await;
}

#[tokio::test]
async fn a_deleted_files_copy_goes_after_thirty_days_and_the_others_stay() {
    // Arrange
    let site = Site::new().await;
    let mut machine = site.machine().await;
    let gone = site.env.committed(&data(1, 5_000)).await;
    site.env.committed(&data(2, 5_000)).await;
    site.step().await;
    site.sync(&mut machine).await;
    site.collect(gone).await;

    // Act
    site.step().await;
    site.env.clock.tick(29 * DAY);
    site.step().await;
    let early = site.work(&machine).await.erase;
    site.env.clock.tick(2 * DAY);
    site.work(&machine).await;
    site.step().await;
    let due = site.work(&machine).await.erase;

    // Assert
    assert!(early.is_empty());
    assert_eq!(due, vec![gone]);
    assert!(site.work(&machine).await.offer.is_empty());
    site.finish().await;
}

#[tokio::test]
async fn two_hundred_files_gone_in_a_day_stop_erasing_until_an_administrator_releases_it() {
    // Arrange
    let site = Site::new().await;
    let machine = site.machine().await;
    let owner = site.env.account;
    site.env
        .db
        .admin_exec(&format!(
            "INSERT INTO storage_copies (machine_id, blob_id, account_id, stored_len, handed_out_at) \
             SELECT '{}', gen_random_uuid(), '{owner}', 1, '2026-11-05T12:00:00Z' FROM generate_series(1, 200)",
            machine.id
        ))
        .await;
    let admin = Actor::Operator;

    // Act
    site.step().await;
    let stopped = site.copies.stopped_at(&admin).await.expect("stop");
    site.env.clock.tick(31 * DAY);
    site.step().await;
    let held_back = site.work(&machine).await.erase.len();
    site.copies.release(&admin).await.expect("release");
    site.step().await;
    let released = site.work(&machine).await.erase.len();

    // Assert
    assert!(stopped.is_some());
    assert_eq!(held_back, 0);
    assert_eq!(released, 200);
    assert_eq!(site.copies.stopped_at(&admin).await.expect("stop"), None);
    site.finish().await;
}

#[tokio::test]
async fn a_removed_computer_is_told_to_erase_everything_until_it_says_so() {
    // Arrange
    let site = Site::new().await;
    let mut machine = site.machine().await;
    site.env.committed(&data(1, 5_000)).await;
    site.step().await;
    site.sync(&mut machine).await;
    let active = site.identity(&machine).await;

    // Act
    let refused = site.copies.erased_everything(active).await;
    site.lending
        .remove_own(&machine.owner, machine.id)
        .await
        .expect("remove");
    let told = site.raw_work(&machine, PLENTY).await;
    let kept = site.rows(&machine, "true").await;
    let removed = site.identity(&machine).await;
    site.copies
        .erased_everything(removed)
        .await
        .expect("struck off");

    // Assert
    assert!(refused.is_err());
    assert_eq!(told, LentWork::EraseEverything);
    assert_eq!(kept, 1);
    assert_eq!(site.rows(&machine, "true").await, 0);
    let own = site.lending.own(&machine.owner).await.expect("own");
    assert!(own.machines.is_empty());
    site.finish().await;
}

#[tokio::test]
async fn copies_a_computer_brings_along_are_used_or_retired_and_never_erased_at_once() {
    // Arrange
    let site = Site::new().await;
    let mut machine = site.machine().await;
    let known = site.env.committed(&data(1, 5_000)).await;
    let bytes = site.env.main_bytes(known).await;
    let files = [
        LentFile {
            blob_id: known,
            stored_len: bytes.len() as u64,
        },
        LentFile {
            blob_id: Uuid::new_v4(),
            stored_len: 10,
        },
    ];
    machine.files.insert(known, bytes);

    // Act
    site.copies.held(machine.id, &files).await.expect("held");
    site.answer(&machine).await;
    site.step().await;
    let now = site.work(&machine).await;
    site.env.clock.tick(31 * DAY);
    site.work(&machine).await;
    site.step().await;
    let later = site.work(&machine).await;

    // Assert
    assert_eq!(site.proven(&machine).await, 1);
    assert!(now.erase.is_empty() && now.fetch.is_empty());
    assert_eq!(later.erase, vec![files[1].blob_id]);
    site.finish().await;
}

#[tokio::test]
async fn deleting_an_account_with_many_files_is_no_mass_deletion() {
    // Arrange
    let site = Site::new().await;
    let machine = site.machine().await;
    let leaving = site.person().await.account_id;
    site.env
        .db
        .admin_exec(&format!(
            "INSERT INTO storage_copies (machine_id, blob_id, account_id, stored_len, handed_out_at) \
             SELECT '{}', gen_random_uuid(), '{leaving}', 1, '2026-11-05T12:00:00Z' FROM generate_series(1, 300)",
            machine.id
        ))
        .await;

    // Act
    site.lending.erase_batch(leaving, 10).await.expect("erase");
    site.step().await;

    // Assert
    let stop = site.copies.stopped_at(&Actor::Operator).await;
    assert_eq!(stop.expect("stop"), None);
    assert_eq!(site.work(&machine).await.erase.len(), 300);
    site.finish().await;
}

#[tokio::test]
async fn a_computer_that_names_absurd_lengths_fills_only_itself() {
    // Arrange
    let site = Site::new().await;
    let liar = site.machine().await;
    let honest = site.machine().await;
    let absurd = [0; 3].map(|_| LentFile {
        blob_id: Uuid::new_v4(),
        stored_len: i64::MAX as u64,
    });

    // Act
    site.copies.held(liar.id, &absurd).await.expect("held");
    let file = site.env.committed(&data(1, 5_000)).await;
    site.step().await;

    // Assert
    assert_eq!(site.work(&honest).await.fetch[0].blob_id, file);
    assert!(site.work(&liar).await.fetch.is_empty());
    site.finish().await;
}
