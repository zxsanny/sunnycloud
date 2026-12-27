//! AZ-4747: files that exist only on lent computers. Whatever happens to a computer, the last good copies are not erased
//! before the file is back on the main server.

use contracts::{
    LentSpace, LentWork, PieceOutcome, RepairIntake as _, RepairOutcome, StorageLending as _,
};
use uuid::Uuid;

use crate::lent::link::body;
use crate::lent::support::{DAY, Machine, PLENTY, Site, Work};

impl Site {
    /// The main server let the file go: only the copies are left.
    pub async fn move_out(&self, blob_id: Uuid) {
        self.env
            .db
            .admin_exec(&format!(
                "UPDATE blobs SET moved_out_at = 'epoch' WHERE id = '{blob_id}'"
            ))
            .await;
        std::fs::remove_file(self.main_file(blob_id)).expect("moved out");
    }

    /// A file that exists only on two computers of two people.
    pub async fn away(&self, seed: u64) -> (Uuid, Machine, Machine) {
        let (blob_id, one, two) = self.copied_twice(seed).await;
        self.move_out(blob_id).await;
        (blob_id, one, two)
    }

    /// Gives back whatever the work asks for.
    async fn give_back(&self, from: &Machine, work: &Work) -> Vec<PieceOutcome> {
        let mut outcomes = Vec::new();
        for file in &work.offer {
            let bytes = &from.files[&file.blob_id];
            outcomes.push(
                self.intake
                    .offer_piece(from.id, file.blob_id, file.stored_len, 0, body(bytes))
                    .await
                    .expect("taken"),
            );
        }
        outcomes
    }

    async fn is_away(&self, blob_id: Uuid) -> bool {
        self.env
            .db
            .admin_count(&format!(
                "SELECT count(*) FROM blobs WHERE id = '{blob_id}' AND moved_out_at IS NOT NULL"
            ))
            .await
            == 1
    }
}

fn nothing(work: &Work) -> bool {
    work.erase.is_empty()
        && work.fetch.is_empty()
        && work.questions.is_empty()
        && work.offer.is_empty()
}

const BACK: PieceOutcome = PieceOutcome::Finished(RepairOutcome::Repaired);

#[tokio::test]
async fn a_moved_file_with_two_good_copies_is_left_alone() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.away(1).await;
    let newcomer = site.machine().await;

    // Act
    site.step().await;
    let work = [
        site.work(&one).await,
        site.work(&two).await,
        site.work(&newcomer).await,
    ];

    // Assert
    assert!(work.iter().all(nothing));
    assert!(site.is_away(blob_id).await);
    site.finish().await;
}

#[tokio::test]
async fn a_computer_silent_for_a_week_brings_its_files_back_from_the_other() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.away(1).await;
    let whole = one.files[&blob_id].clone();

    // Act: only one of the two is heard from again.
    site.env.clock.tick(6 * DAY);
    site.work(&one).await;
    site.step().await;
    let after_six_days = site.work(&one).await;
    site.env.clock.tick(2 * DAY);
    site.work(&one).await;
    site.step().await;
    let after_eight_days = site.work(&one).await;
    let given = site.give_back(&one, &after_eight_days).await;
    site.step().await;
    let then = site.work(&one).await;

    // Assert
    assert!(nothing(&after_six_days));
    assert_eq!(given, [BACK]);
    assert!(!site.is_away(blob_id).await);
    assert_eq!(std::fs::read(site.main_file(blob_id)).expect("back"), whole);
    assert!(then.offer.is_empty());
    assert_eq!(site.rows(&two, "erase_ordered_at IS NULL").await, 1);
    site.finish().await;
}

#[tokio::test]
async fn a_removed_computer_gives_back_what_exists_nowhere_else_before_it_erases() {
    // Arrange: a moved file on both, and the other computer is gone as well.
    let site = Site::new().await;
    let (blob_id, one, two) = site.away(1).await;
    for machine in [&one, &two] {
        site.lending
            .remove_own(&machine.owner, machine.id)
            .await
            .expect("removed");
    }
    site.step().await;
    let own = site.lending.own(&one.owner).await.expect("own");
    assert_eq!(own.machines[0].copies.giving_back, 1);

    // Act
    let LentWork::Some {
        erase,
        fetch,
        questions,
        offer,
    } = site.raw_work(&one, PLENTY).await
    else {
        panic!("told to erase the last copies");
    };
    let farewell = Work {
        erase,
        fetch,
        questions,
        offer,
    };
    site.step().await;
    let given = site.give_back(&one, &farewell).await;
    let last = [
        site.raw_work(&one, PLENTY).await,
        site.raw_work(&two, PLENTY).await,
    ];

    // Assert
    assert!(
        farewell.erase.is_empty() && farewell.fetch.is_empty() && farewell.questions.is_empty()
    );
    assert_eq!(given, [BACK]);
    assert!(site.main_file(blob_id).exists());
    assert_eq!(last, [LentWork::EraseEverything, LentWork::EraseEverything]);
    site.finish().await;
}

#[tokio::test]
async fn a_removed_computer_whose_files_are_safe_elsewhere_erases_at_once() {
    // Arrange: three people hold the moved file.
    let site = Site::new().await;
    let (blob_id, one, _two) = site.copied_twice(1).await;
    let mut three = site.machine().await;
    let bytes = one.files[&blob_id].clone();
    let file = contracts::LentFile {
        blob_id,
        stored_len: bytes.len() as u64,
    };
    three.files.insert(blob_id, bytes);
    site.copies_held(&three, file).await;
    site.answer(&three).await;
    site.step().await;
    site.move_out(blob_id).await;

    // Act
    site.lending
        .remove_own(&one.owner, one.id)
        .await
        .expect("removed");
    let work = site.raw_work(&one, PLENTY).await;

    // Assert
    assert_eq!(site.proven(&three).await, 1);
    assert_eq!(work, LentWork::EraseEverything);
    site.finish().await;
}

#[tokio::test]
async fn a_lowered_limit_erases_a_moved_files_copy_only_after_the_file_is_back() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, _two) = site.away(1).await;
    let little = LentSpace {
        limit: 1000,
        ..PLENTY
    };

    // Act
    site.work_with(&one, little).await;
    site.step().await;
    let first = site.work_with(&one, little).await;
    let given = site.give_back(&one, &first).await;
    site.step().await;
    let second = site.work_with(&one, little).await;

    // Assert
    assert!(
        first.erase.is_empty(),
        "the last copies were ordered erased"
    );
    assert_eq!(given, [BACK]);
    assert_eq!(second.erase, [blob_id]);
    site.finish().await;
}

#[tokio::test]
async fn a_copy_reported_lost_is_not_fetched_from_a_server_without_the_file() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.away(1).await;

    // Act
    site.copies_lost(&one, blob_id).await;
    site.step().await;
    let loser = site.work(&one).await;
    let other = site.work(&two).await;
    let given = site.give_back(&two, &other).await;
    let loser_after = site.work(&one).await;

    // Assert
    assert!(nothing(&loser));
    assert_eq!(given, [BACK]);
    assert_eq!(loser_after.fetch.len(), 1);
    site.finish().await;
}

#[tokio::test]
async fn deleting_the_account_or_the_file_still_erases_the_copies() {
    // Arrange
    let site = Site::new().await;
    let (deleted, one, _) = site.away(1).await;
    site.env
        .db
        .admin_exec(&format!(
            "UPDATE accounts SET state = 'deleting' WHERE id = (SELECT account_id FROM blobs WHERE id = '{deleted}')"
        ))
        .await;

    // Act
    let work = site.work(&one).await;

    // Assert
    assert_eq!(work.erase, [deleted]);
    site.finish().await;
}

#[tokio::test]
async fn after_an_older_database_a_missing_file_is_asked_from_whoever_says_it_holds_it() {
    // Arrange: the restored database knows neither the move nor the copies.
    let site = Site::new().await;
    let (blob_id, one, _) = site.away(1).await;
    let stored_len = one.files[&blob_id].len() as u64;
    site.env.db.admin_exec("DELETE FROM storage_copies").await;
    site.env
        .db
        .admin_exec("UPDATE blobs SET moved_out_at = NULL, unavailable_at = 'epoch'")
        .await;

    // Act
    site.copies_held(
        &one,
        contracts::LentFile {
            blob_id,
            stored_len,
        },
    )
    .await;
    let work = site.work(&one).await;
    let given = site.give_back(&one, &work).await;

    // Assert
    assert_eq!(given, [BACK]);
    assert!(site.main_file(blob_id).exists());
    site.finish().await;
}
