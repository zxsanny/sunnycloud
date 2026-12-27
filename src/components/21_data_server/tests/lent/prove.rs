//! What makes a copy count: only a right answer about the whole file, given without help from the main server.

use contracts::{CopyAnswer, LentCopies, LentCopyError, LentFile, LentTally, StorageLending};

use crate::lent::support::{DAY, PLENTY, Site, data, digest};

async fn one_copy(site: &Site) -> (crate::lent::support::Machine, LentFile) {
    let mut machine = site.machine().await;
    site.env.committed(&data(1, 150_000)).await;
    site.step().await;
    let file = site.work(&machine).await.fetch[0];
    let bytes = site.fetch(&machine, file).await.expect("handed out");
    machine.files.insert(file.blob_id, bytes);
    (machine, file)
}

#[tokio::test]
async fn a_copy_counts_after_the_right_answer_and_is_asked_about_again_a_month_later() {
    // Arrange
    let site = Site::new().await;
    let (machine, file) = one_copy(&site).await;

    // Act
    site.copies.held(machine.id, &[file]).await.expect("held");
    let claimed_only = site.proven(&machine).await;
    let first_key = site.work(&machine).await.questions[0].key;
    site.answer(&machine).await;
    let unchecked = site.proven(&machine).await;
    site.step().await;
    let proven = site.proven(&machine).await;
    let soon = site.work(&machine).await.questions.len();
    site.env.clock.tick(31 * DAY);
    let again = site.work(&machine).await.questions;
    let while_asked = site.proven(&machine).await;
    site.env.clock.tick(2 * DAY);
    let after_silence = site.work(&machine).await;
    let unanswered = site.proven(&machine).await;

    // Assert
    assert_eq!((claimed_only, unchecked, proven), (0, 0, 1));
    assert_eq!(soon, 0);
    assert_eq!(again.len(), 1);
    assert_ne!(again[0].key, first_key);
    assert_eq!((while_asked, unanswered), (1, 0));
    assert_eq!(
        (after_silence.questions.len(), after_silence.fetch.len()),
        (1, 0)
    );
    site.finish().await;
}

#[tokio::test]
async fn a_wrong_answer_makes_the_copy_fetched_again() {
    // Arrange
    let site = Site::new().await;
    let (mut machine, file) = one_copy(&site).await;
    let bytes = machine.files.get_mut(&file.blob_id).expect("copy");
    bytes[100] ^= 1;
    site.copies.held(machine.id, &[file]).await.expect("held");

    // Act
    site.answer(&machine).await;
    site.step().await;

    // Assert
    assert_eq!(site.proven(&machine).await, 0);
    assert_eq!(site.work(&machine).await.fetch, vec![file]);
    site.finish().await;
}

#[tokio::test]
async fn while_a_question_is_open_nothing_is_handed_out_and_a_new_hand_out_ends_the_proof() {
    // Arrange
    let site = Site::new().await;
    let (machine, file) = one_copy(&site).await;
    site.copies.held(machine.id, &[file]).await.expect("held");
    let question = site.work(&machine).await.questions[0].clone();

    // Act
    let during = site.fetch(&machine, file).await;
    let answer = CopyAnswer {
        question_id: question.id,
        digest: digest(&question.key, &machine.files[&file.blob_id]),
    };
    site.copies
        .answer(machine.id, &[answer])
        .await
        .expect("answer");
    site.step().await;
    let proven = site.proven(&machine).await;
    let after = site.fetch(&machine, file).await;
    let proven_after = site.proven(&machine).await;

    // Assert
    assert!(matches!(during, Err(LentCopyError::NotAvailable)));
    assert_eq!(proven, 1);
    assert!(after.is_ok());
    assert_eq!(proven_after, 0);
    site.finish().await;
}

#[tokio::test]
async fn a_late_or_foreign_answer_and_a_damaged_own_file_give_no_verdict() {
    // Arrange
    let site = Site::new().await;
    let (machine, file) = one_copy(&site).await;
    let stranger = site.machine().await;
    site.copies.held(machine.id, &[file]).await.expect("held");
    let question = site.work(&machine).await.questions[0].clone();
    let answer = CopyAnswer {
        question_id: question.id,
        digest: [0; 32],
    };

    // Act
    site.copies
        .answer(stranger.id, std::slice::from_ref(&answer))
        .await
        .expect("ignored");
    site.env.clock.tick(DAY);
    site.copies
        .answer(machine.id, &[answer])
        .await
        .expect("ignored");
    site.step().await;
    let after_late = site.rows(&machine, "claimed_at IS NOT NULL").await;
    let main = sunnycloud_blobstore::blob_path(
        &site.env.scratch.join("main").join("volume"),
        file.blob_id,
    );
    let mut bytes = std::fs::read(&main).expect("own file");
    bytes[100] ^= 1;
    std::fs::write(&main, bytes).expect("damage");
    site.answer(&machine).await;
    site.step().await;

    // Assert
    assert_eq!(after_late, 1);
    assert_eq!(site.rows(&machine, "claimed_at IS NOT NULL").await, 1);
    assert_eq!(site.proven(&machine).await, 0);
    site.finish().await;
}

#[tokio::test]
async fn a_damaged_file_is_asked_for_where_it_is_held_and_the_proven_copy_first() {
    // Arrange: two damaged files, the second one proven.
    let site = Site::new().await;
    let (machine, first) = one_copy(&site).await;
    let blob_id = site.env.committed(&data(9, 3000)).await;
    site.step().await;
    let fetch = site.work(&machine).await.fetch;
    let second = *fetch
        .iter()
        .find(|file| file.blob_id == blob_id)
        .expect("assigned");
    for file in [first, second] {
        site.env.mark_unavailable(file.blob_id).await;
    }

    // Act
    let not_held = site.work(&machine).await.offer;
    for file in [first, second] {
        site.copies_held(&machine, file).await;
    }
    site.env
        .db
        .admin_exec(&format!(
            "UPDATE storage_copies SET proven_at = claimed_at WHERE blob_id = '{blob_id}'"
        ))
        .await;
    let held = site.work(&machine).await.offer;

    // Assert
    assert!(not_held.is_empty());
    assert_eq!(held, [second, first]);
    site.finish().await;
}

#[tokio::test]
async fn the_owners_list_shows_the_reported_space_and_how_many_copies_are_proven() {
    // Arrange
    let site = Site::new().await;
    let (machine, file) = one_copy(&site).await;
    site.env.committed(&data(2, 10)).await;
    site.step().await;

    // Act
    site.copies.held(machine.id, &[file]).await.expect("held");
    site.answer(&machine).await;
    site.step().await;
    let own = site.lending.own(&machine.owner).await.expect("own");

    // Assert
    assert_eq!(own.machines[0].space, Some(PLENTY));
    assert_eq!(
        own.machines[0].copies,
        LentTally {
            files: 2,
            proven_files: 1,
            proven_bytes: file.stored_len,
            giving_back: 0,
        }
    );
    site.finish().await;
}
