//! Copies that are all that is left of a file, although nothing in the database says so, and computers that try to count
//! without keeping the bytes.

use contracts::{
    ByteRange, LentCopies as _, LentCopyError, LentFile, LentSpace, LentWork, PieceOutcome,
    RepairIntake as _, RepairIntakeError, RepairOutcome, StorageLending as _,
};
use uuid::Uuid;

use crate::lent::link::body;
use crate::lent::support::{Machine, PLENTY, Site};

impl Site {
    async fn offered(
        &self,
        from: &Machine,
        blob_id: Uuid,
    ) -> Result<PieceOutcome, RepairIntakeError> {
        let bytes = &from.files[&blob_id];
        self.intake
            .offer_piece(from.id, blob_id, bytes.len() as u64, 0, body(bytes))
            .await
    }
}

fn offers(work: &LentWork) -> Vec<Uuid> {
    match work {
        LentWork::EraseEverything => panic!("told to erase the last copies"),
        LentWork::Some { offer, .. } => offer.iter().map(|file| file.blob_id).collect(),
    }
}

#[tokio::test]
async fn a_removed_computer_gives_back_a_file_the_server_only_believes_to_have() {
    // Arrange: an older database was restored. It says the file is on the main disk, where it is not.
    let site = Site::new().await;
    let (blob_id, one, two) = site.copied_twice(1).await;
    std::fs::remove_file(site.main_file(blob_id)).expect("absent");
    for machine in [&one, &two] {
        site.lending
            .remove_own(&machine.owner, machine.id)
            .await
            .expect("removed");
    }

    // Act
    let first = site.raw_work(&one, PLENTY).await;
    let given = site.offered(&one, blob_id).await.expect("taken");
    let last = [
        site.raw_work(&one, PLENTY).await,
        site.raw_work(&two, PLENTY).await,
    ];

    // Assert
    assert_eq!(offers(&first), [blob_id]);
    assert_eq!(given, PieceOutcome::Finished(RepairOutcome::Repaired));
    assert!(site.main_file(blob_id).exists());
    assert_eq!(last, [LentWork::EraseEverything, LentWork::EraseEverything]);
    site.finish().await;
}

#[tokio::test]
async fn a_lowered_limit_never_erases_copies_of_a_file_that_is_absent_or_damaged() {
    // Arrange: one file is damaged and known to be, the other is absent and nobody noticed.
    let site = Site::new().await;
    let (absent, mut one, mut two) = site.copied_twice(1).await;
    let damaged = site
        .env
        .committed(&crate::lent::support::data(2, 90_000))
        .await;
    site.step().await;
    site.sync(&mut one).await;
    site.sync(&mut two).await;
    std::fs::remove_file(site.main_file(absent)).expect("absent");
    site.damage(damaged).await;
    let little = LentSpace {
        limit: 1000,
        ..PLENTY
    };

    // Act
    site.work_with(&one, little).await;
    site.step().await;
    let work = site.work_with(&one, little).await;
    let mut asked: Vec<Uuid> = work.offer.iter().map(|file| file.blob_id).collect();
    for blob_id in [absent, damaged] {
        site.offered(&one, blob_id).await.expect("taken");
    }
    site.step().await;
    let mut after = site.work_with(&one, little).await.erase;

    // Assert
    let mut both = [absent, damaged];
    both.sort();
    asked.sort();
    after.sort();
    assert!(work.erase.is_empty(), "the last copies were ordered erased");
    assert_eq!(asked, both);
    assert_eq!(after, both);
    site.finish().await;
}

#[tokio::test]
async fn a_copy_counts_again_once_its_computer_has_room_for_it() {
    // Arrange: over the limit while the file was away.
    let site = Site::new().await;
    let (_, one, _two) = site.away(1).await;
    let little = LentSpace {
        limit: 1000,
        ..PLENTY
    };
    site.work_with(&one, little).await;
    site.step().await;
    let leaving = site.rows(&one, "leaving").await;

    // Act
    site.work(&one).await;
    site.step().await;

    // Assert
    assert_eq!((leaving, site.rows(&one, "leaving").await), (1, 0));
    site.finish().await;
}

#[tokio::test]
async fn a_file_that_does_not_fit_waits_with_its_computer() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.away(1).await;
    site.lending
        .remove_own(&two.owner, two.id)
        .await
        .expect("removed");
    site.step().await;
    *site.disk.full.lock().expect("a lock") = true;

    // Act
    let refused = site.offered(&one, blob_id).await;
    let asked_again = offers(&site.raw_work(&two, PLENTY).await);
    *site.disk.full.lock().expect("a lock") = false;
    let given = site.offered(&one, blob_id).await.expect("taken");

    // Assert
    assert!(matches!(refused, Err(RepairIntakeError::NotEligible)));
    assert_eq!(asked_again, [blob_id]);
    assert_eq!(given, PieceOutcome::Finished(RepairOutcome::Repaired));
    site.finish().await;
}

#[tokio::test]
async fn a_second_computer_of_the_same_person_cannot_fetch_a_file_the_first_is_asked_about() {
    // Arrange: a question to the first one is open; the second says it had the file and lost it.
    let site = Site::new().await;
    let (blob_id, one, _) = site.copied_twice(1).await;
    let helper = site.machine_of(&one.owner, PLENTY).await;
    let stored_len = one.files[&blob_id].len() as u64;
    let file = LentFile {
        blob_id,
        stored_len,
    };
    site.copies_held(&helper, file).await;
    site.copies_lost(&helper, blob_id).await;
    let range = ByteRange { start: 0, end: 0 };
    let before = site.copies.open(helper.id, blob_id, range).await.is_ok();
    site.env
        .db
        .admin_exec(&format!(
            "UPDATE storage_copies SET proven_at = NULL WHERE machine_id = '{}'",
            one.id
        ))
        .await;
    let asked = site.work(&one).await.questions.len();

    // Act
    let while_asked = site.copies.open(helper.id, blob_id, range).await;
    let listed = site.work(&helper).await.fetch;

    // Assert
    assert!(before);
    assert_eq!(asked, 1);
    assert!(matches!(while_asked, Err(LentCopyError::NotAvailable)));
    assert!(listed.is_empty());
    site.finish().await;
}

#[tokio::test]
async fn copies_are_checked_and_files_chosen_only_where_a_computer_can_be_read() {
    // Arrange: a file that left, checked last more than a week ago; one of its computers has no reading connection.
    let site = Site::new().await;
    let (blob_id, one, two) = site.away(1).await;
    site.env
        .db
        .admin_exec("UPDATE storage_copies SET proven_at = proven_at - interval '8 days'")
        .await;
    site.disk
        .connected
        .lock()
        .expect("a lock")
        .retain(|id| *id != two.id);

    // Act
    site.step().await;

    // Assert
    let checked = site.disk.checked.lock().expect("a lock").clone();
    assert_eq!(checked, [(blob_id, one.id)]);
    site.finish().await;
}
