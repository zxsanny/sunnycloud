//! Which computer gets a file, and that nothing leaves the main server off the record.

use contracts::{ByteRange, LentCopies, LentCopyError, LentFile, LentSpace, StorageLending};

use crate::lent::support::{DAY, PLENTY, Site, data};

#[tokio::test]
async fn a_file_goes_to_two_people_as_stored_and_a_preview_to_nobody() {
    // Arrange
    let site = Site::new().await;
    let first = site.machine().await;
    let twin = site.machine_of(&first.owner, PLENTY).await;
    let second = site.machine().await;
    let file = site.env.committed(&data(1, 150_000)).await;
    let preview = site.env.committed(&data(2, 5_000)).await;
    site.env.derived(preview, "preview").await;

    // Act
    site.step().await;
    site.step().await;

    // Assert
    let own = site.work(&first).await.fetch.len() + site.work(&twin).await.fetch.len();
    assert_eq!(own, 1, "one person holds one copy");
    let fetch = site.work(&second).await.fetch;
    assert_eq!(fetch.len(), 1);
    assert_eq!(fetch[0].blob_id, file);
    let bytes = site.fetch(&second, fetch[0]).await.expect("handed out");
    assert_eq!(bytes, site.env.main_bytes(file).await);
    site.finish().await;
}

#[tokio::test]
async fn only_an_assigned_file_leaves_in_short_ranges_and_only_after_it_is_on_record() {
    // Arrange
    let site = Site::new().await;
    let machine = site.machine().await;
    let file = site.env.committed(&data(1, 5_000)).await;
    site.step().await;
    let late = site.env.committed(&data(2, 5_000)).await;
    let before = site.rows(&machine, "handed_out_at IS NOT NULL").await;
    let first_byte = ByteRange { start: 0, end: 0 };
    let too_long = ByteRange {
        start: 0,
        end: 64 * 1024 * 1024,
    };

    // Act
    let unassigned = site.copies.open(machine.id, late, first_byte).await;
    let long = site.copies.open(machine.id, file, too_long).await;
    let handed = site.copies.open(machine.id, file, first_byte).await;
    let after = site.rows(&machine, "handed_out_at IS NOT NULL").await;
    site.lending
        .remove_own(&machine.owner, machine.id)
        .await
        .expect("remove");
    let removed = site.copies.open(machine.id, file, first_byte).await;

    // Assert
    assert!(matches!(unassigned, Err(LentCopyError::NotAvailable)));
    assert!(matches!(long, Err(LentCopyError::RangeNotSatisfiable)));
    assert!(handed.is_ok());
    assert_eq!((before, after), (0, 1));
    assert!(matches!(removed, Err(LentCopyError::NotAvailable)));
    drop(handed);
    site.finish().await;
}

#[tokio::test]
async fn a_full_computer_gets_nothing_and_a_lowered_limit_gives_copies_back() {
    // Arrange
    let site = Site::new().await;
    let owner = site.person().await;
    let small = LentSpace {
        limit: 12_000,
        used: 0,
        free: 1 << 40,
    };
    let mut machine = site.machine_of(&owner, small).await;
    for seed in 0..4 {
        site.env.committed(&data(seed, 5_000)).await;
    }

    // Act
    site.step().await;
    let assigned = site.work_with(&machine, small).await.fetch;
    for file in assigned.iter().copied() {
        let bytes = site.fetch(&machine, file).await.expect("handed out");
        machine.files.insert(file.blob_id, bytes);
    }
    let lowered = LentSpace {
        limit: 6_000,
        ..small
    };
    site.work_with(&machine, lowered).await;
    site.step().await;
    let erase = site.work_with(&machine, lowered).await.erase;

    // Assert
    assert_eq!(assigned.len(), 2);
    assert_eq!(erase.len(), 1);
    site.finish().await;
}

#[tokio::test]
async fn a_computer_silent_for_a_week_is_replaced_and_its_copies_stay_on_record() {
    // Arrange
    let site = Site::new().await;
    let silent = site.machine().await;
    let second = site.machine().await;
    let file = site.env.committed(&data(1, 5_000)).await;
    site.step().await;
    let third = site.machine().await;

    // Act
    site.step().await;
    let too_early = site.work(&third).await.fetch.len();
    site.env.clock.tick(8 * DAY);
    site.work(&second).await;
    site.work(&third).await;
    site.step().await;
    let replaced: Vec<LentFile> = site.work(&third).await.fetch;

    // Assert
    assert_eq!(too_early, 0);
    assert_eq!(replaced.len(), 1);
    assert_eq!(replaced[0].blob_id, file);
    assert_eq!(site.rows(&silent, "erase_ordered_at IS NULL").await, 1);
    site.finish().await;
}
