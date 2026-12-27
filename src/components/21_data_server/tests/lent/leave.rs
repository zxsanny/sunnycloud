//! AZ-4750, AZ-4749 and AZ-4751: which files leave a full main disk and when, the weekly check of those that left, and the
//! space lent computers add.

use std::sync::Arc;
use std::time::Duration;

use contracts::{
    Actor, CopyCheck, Fault, LentSpace, MainRoom, SharedSpace, StorageLending as _, async_trait,
};
use sunnycloud_data_server::LentSharedSpace;
use uuid::Uuid;

use crate::lent::support::{DAY, Machine, PLENTY, Site, data};

const HOUR: Duration = Duration::from_secs(3600);
const LOW: MainRoom = MainRoom {
    total: 1_000_000,
    free: 140_000,
};

impl Site {
    fn set_room(&self, room: MainRoom) {
        *self.disk.room.lock().expect("a lock") = room;
    }

    async fn exec(&self, statement: &str) {
        self.env.db.admin_exec(statement).await;
    }

    async fn is_old(&self, blob_id: Uuid) {
        self.exec(&format!(
            "UPDATE blobs SET created_at = created_at - interval '31 days' WHERE id = '{blob_id}'"
        ))
        .await;
    }

    /// Off this disk and marked so, or neither.
    async fn has_left(&self, blob_id: Uuid) -> bool {
        let marked = self
            .env
            .db
            .admin_count(&format!(
                "SELECT count(*) FROM blobs WHERE id = '{blob_id}' AND moved_out_at IS NOT NULL"
            ))
            .await
            == 1;
        assert_eq!(marked, !self.main_file(blob_id).exists());
        marked
    }

    async fn moves(&self) -> i64 {
        self.env
            .db
            .admin_count("SELECT count(*) FROM storage_moves")
            .await
    }

    /// An old file with two good copies, about to leave: both computers are asked, none has answered.
    async fn about_to_leave(&self) -> (Uuid, Machine, Machine) {
        let (blob_id, one, two) = self.copied_twice(1).await;
        self.is_old(blob_id).await;
        self.set_room(LOW);
        self.step().await;
        assert_eq!(self.moves().await, 1);
        (blob_id, one, two)
    }
}

#[tokio::test]
async fn the_largest_old_files_leave_once_both_computers_answer_for_this_move() {
    // Arrange: two files that may leave, and four that may not.
    let site = Site::new().await;
    let (mut one, mut two) = (site.machine().await, site.machine().await);
    let mut files = Vec::new();
    for len in [150_000, 100_000, 300_000, 310_000, 320_000] {
        files.push(site.env.committed(&data(len as u64, len)).await);
    }
    let [large, small, young, preview, damaged] = files[..] else {
        panic!("five files");
    };
    site.step().await;
    site.sync(&mut one).await;
    site.sync(&mut two).await;
    let once = site.env.committed(&data(9, 330_000)).await;
    site.step().await;
    site.sync(&mut one).await;
    for file in [large, small, preview, damaged, once] {
        site.is_old(file).await;
    }
    site.env.derived(preview, "thumb").await;
    site.env.mark_unavailable(damaged).await;

    // Act: 60,000 bytes are missing to a fifth of the disk; the larger file is more than enough.
    site.step().await;
    let with_room_enough = site.moves().await;
    site.set_room(LOW);
    site.step().await;
    site.step().await;
    let chosen = site.moves().await;
    let asked = [
        site.work(&one).await.questions,
        site.work(&two).await.questions,
    ];
    let before_any_answer = site.has_left(large).await;
    site.answer(&one).await;
    site.step().await;
    let after_one_answer = site.has_left(large).await;
    site.answer(&two).await;
    site.step().await;

    // Assert
    assert_eq!((with_room_enough, chosen), (0, 1));
    assert!(
        asked
            .iter()
            .all(|questions| questions.iter().any(|question| question.blob_id == large))
    );
    assert!(!before_any_answer);
    assert!(!after_one_answer);
    assert!(site.has_left(large).await);
    for file in [small, young, preview, damaged, once] {
        assert!(!site.has_left(file).await);
    }
    site.finish().await;
}

#[tokio::test]
async fn an_answer_to_an_earlier_question_never_lets_a_file_go() {
    // Arrange: both computers hold an open question from before the move and answer that one.
    let site = Site::new().await;
    let (blob_id, one, two) = site.copied_twice(1).await;
    site.is_old(blob_id).await;
    site.exec(
        "UPDATE storage_copies SET proven_at = proven_at - interval '30 days' + interval '1 hour'",
    )
    .await;
    site.env.clock.tick(HOUR / 2);
    site.work(&one).await;
    site.work(&two).await;
    site.env.clock.tick(HOUR);
    site.work(&one).await;
    site.work(&two).await;
    site.exec("UPDATE storage_copies SET proven_at = 'epoch'::timestamptz + interval '1 microsecond' * (SELECT extract(epoch FROM asked_at) * 1000000 FROM storage_questions q WHERE q.blob_id = storage_copies.blob_id LIMIT 1)")
        .await;
    site.set_room(LOW);
    site.step().await;
    let begun = site.moves().await;

    // Act
    site.answer(&one).await;
    site.answer(&two).await;
    site.step().await;
    let after_the_earlier = site.has_left(blob_id).await;
    site.answer(&one).await;
    site.answer(&two).await;
    site.step().await;

    // Assert
    assert_eq!(begun, 1);
    assert!(!after_the_earlier);
    assert!(site.has_left(blob_id).await);
    site.finish().await;
}

/// What happens between the last answer and the step that would let the file go.
#[derive(Debug, Clone, Copy)]
enum Meanwhile {
    Silent,
    OwnerBlocked,
    SamePerson,
    Lost,
    LimitLowered,
    Removed,
    Unreadable,
    WrongPieces,
    Damaged,
    AccountDeleted,
}

#[tokio::test]
async fn a_file_stays_when_anything_changed_since_the_answers() {
    use Meanwhile as M;
    for meanwhile in [
        M::Silent,
        M::OwnerBlocked,
        M::SamePerson,
        M::Lost,
        M::LimitLowered,
        M::Removed,
        M::Unreadable,
        M::WrongPieces,
        M::Damaged,
        M::AccountDeleted,
    ] {
        // Arrange
        let site = Site::new().await;
        let (blob_id, one, two) = site.about_to_leave().await;
        site.answer(&one).await;
        site.answer(&two).await;
        let (owner, other) = (two.owner.account_id, one.owner.account_id);

        // Act
        match meanwhile {
            M::Silent => {
                site.env.clock.tick(HOUR / 4);
                site.work(&one).await;
            }
            M::OwnerBlocked => {
                site.exec(&format!(
                    "UPDATE accounts SET state = 'disabled' WHERE id = '{owner}'"
                ))
                .await;
            }
            M::SamePerson => {
                site.exec(&format!(
                    "UPDATE storage_machines SET account_id = '{other}' WHERE account_id = '{owner}'"
                ))
                .await;
            }
            M::Lost => site.copies_lost(&two, blob_id).await,
            M::LimitLowered => {
                site.work_with(
                    &two,
                    LentSpace {
                        limit: 10,
                        ..PLENTY
                    },
                )
                .await;
            }
            M::Removed => {
                let removed = site.lending.remove_own(&two.owner, two.id).await;
                removed.expect("removed");
            }
            M::Unreadable | M::WrongPieces => {
                let check = match meanwhile {
                    M::WrongPieces => CopyCheck::Wrong,
                    _ => CopyCheck::Unreachable,
                };
                site.disk
                    .checks
                    .lock()
                    .expect("a lock")
                    .insert(two.id, check);
            }
            M::Damaged => site.env.mark_unavailable(blob_id).await,
            M::AccountDeleted => {
                site.exec("UPDATE accounts SET state = 'deleting' WHERE id = (SELECT account_id FROM blobs LIMIT 1)")
                    .await;
            }
        }
        site.step().await;

        // Assert
        assert!(!site.has_left(blob_id).await, "{meanwhile:?}");
        site.finish().await;
    }
}

#[tokio::test]
async fn a_move_ends_after_a_day_and_may_start_again() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.about_to_leave().await;
    site.answer(&one).await;

    // Act: the other computer answers a day late.
    site.env.clock.tick(DAY - HOUR);
    site.step().await;
    let kept = site.moves().await;
    site.env.clock.tick(HOUR);
    site.set_room(MainRoom {
        total: 100,
        free: 100,
    });
    site.step().await;
    let ended = site.moves().await;
    site.answer(&two).await;
    site.step().await;
    let late = site.has_left(blob_id).await;
    site.set_room(LOW);
    site.step().await;
    let while_silent = site.moves().await;
    for machine in [&one, &two] {
        site.work(machine).await;
    }
    site.step().await;
    for machine in [&one, &two] {
        site.answer(machine).await;
    }
    site.step().await;

    // Assert
    assert_eq!((kept, ended, while_silent), (1, 0, 0));
    assert!(!late);
    assert!(site.has_left(blob_id).await);
    site.finish().await;
}

#[tokio::test]
async fn copies_of_files_that_left_are_read_every_week() {
    // Arrange
    let site = Site::new().await;
    let (blob_id, one, two) = site.away(1).await;
    let stays = site.env.committed(&data(2, 5_000)).await;
    let count = |site: &Site| site.disk.checked.lock().expect("a lock").len();

    // Act
    site.env.clock.tick(6 * DAY);
    site.step().await;
    let within_a_week = count(&site);
    site.env.clock.tick(DAY);
    let mut asked = Vec::new();
    for check in [CopyCheck::Unreachable, CopyCheck::Right] {
        for machine in [&one, &two] {
            site.work(machine).await;
            site.disk
                .checks
                .lock()
                .expect("a lock")
                .insert(machine.id, check);
        }
        site.step().await;
        asked.push(count(&site));
    }
    site.step().await;
    asked.push(count(&site));
    let of_other_files = site
        .disk
        .checked
        .lock()
        .expect("a lock")
        .iter()
        .any(|(blob, _)| *blob == stays);

    // Assert: a computer that could not be read is asked again, a right answer lasts for a week.
    assert_eq!(within_a_week, 0);
    assert_eq!(asked, [2, 4, 4]);
    assert!(!of_other_files);
    assert_eq!((site.proven(&one).await, site.proven(&two).await), (1, 1));
    assert!(site.has_left(blob_id).await);
    site.finish().await;
}

struct Main(i64);

#[async_trait]
impl SharedSpace for Main {
    async fn free_bytes(&self) -> Result<i64, Fault> {
        Ok(self.0)
    }
}

#[tokio::test]
async fn computers_that_are_mostly_on_add_space_after_a_day() {
    // Arrange: two people's computers are always on, a third one is heard from every other hour.
    let site = Site::new().await;
    let space = |limit| LentSpace {
        limit,
        used: 0,
        free: 5000,
    };
    let owners = [
        site.person().await,
        site.person().await,
        site.person().await,
    ];
    let one = site.machine_of(&owners[0], space(1000)).await;
    let two = site.machine_of(&owners[1], space(9000)).await;
    let half = site.machine_of(&owners[2], space(4000)).await;
    let shared = LentSharedSpace::new(
        site.env.api.clone(),
        site.env.clock.clone(),
        site.epoch.clone(),
        Arc::new(Main(70)),
    );

    // Act
    let mut free = Vec::new();
    for hour in 1..=24 {
        site.env.clock.tick(HOUR);
        site.work_with(&one, space(1000)).await;
        site.work_with(&two, space(9000)).await;
        if hour % 2 == 0 {
            site.work_with(&half, space(4000)).await;
        }
        if hour >= 23 {
            free.push(shared.free_bytes().await.expect("measured"));
        }
    }
    let moved = site.env.committed(&data(1, 300)).await;
    site.exec(&format!(
        "UPDATE blobs SET moved_out_at = 'epoch' WHERE id = '{moved}'"
    ))
    .await;
    free.push(shared.free_bytes().await.expect("measured"));
    let pool = site.lending.pool(&Actor::Operator).await.expect("measured");
    site.env.clock.tick(4 * HOUR);
    site.work_with(&one, space(1000)).await;
    free.push(shared.free_bytes().await.expect("measured"));

    // Assert: one gives 1000, two its free 5000; what both hold fits twice.
    assert_eq!(free, [70, 1070, 770, 70]);
    assert_eq!(
        (pool.added_bytes, pool.moved_files, pool.moved_bytes),
        (700, 1, 300)
    );
    drop(shared);
    site.finish().await;
}
